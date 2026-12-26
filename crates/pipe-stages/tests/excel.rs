//! EXCEL reader and writer: JSON object records from and to a workbook.

#![cfg(feature = "excel")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pipe_core::{PipelineBuilder, Record, StageCtx};
use pipe_stages::{run_spec, StageRegistry};
use rust_xlsxwriter::{ExcelDateTime, Format, Workbook};
use serde_json::Value;

fn run_spec_collect(spec: &str) -> Vec<String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut reg = StageRegistry::default();
    reg.register(">>COLLECT", {
        let sink_out = Rc::clone(&collected);
        move |_| pipe_stages::collect_to(Rc::clone(&sink_out))
    });
    let full = format!("{spec} | >>COLLECT");
    let parsed = pipe_parser::parse_pipeline(&full).expect("parse");
    pipe_stages::run_parsed(&parsed, &reg).unwrap();
    let result = collected.borrow().clone();
    result
}

fn err_of(spec: &str) -> String {
    run_spec(spec).unwrap_err().to_string()
}

fn temp_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "portable-pipelines-excel-{label}-{}.xlsx",
        std::process::id()
    ))
}

fn write_orders(path: &Path) {
    let _ = std::fs::remove_file(path);
    let mut workbook = Workbook::new();
    {
        let orders = workbook.add_worksheet();
        orders.set_name("orders").unwrap();
        orders.write_string(0, 0, "customer").unwrap();
        orders.write_string(0, 1, "amount").unwrap();
        orders.write_string(0, 2, "region").unwrap();
        orders.write_string(0, 3, "qty").unwrap();
        orders.write_string(1, 0, "Ann").unwrap();
        orders.write_number(1, 1, 120.0).unwrap();
        orders.write_string(1, 2, "East").unwrap();
        orders.write_number(1, 3, 3.0).unwrap();
        orders.write_string(2, 0, "Ben").unwrap();
        orders.write_number(2, 1, 80.0).unwrap();
        orders.write_string(2, 2, "West").unwrap();
        orders.write_number(2, 3, 1.0).unwrap();
        orders.write_string(3, 0, "Cam").unwrap();
        orders.write_number(3, 1, 200.0).unwrap();
        orders.write_string(3, 2, "East").unwrap();
        orders.write_number(3, 3, 2.0).unwrap();
    }
    {
        let west = workbook.add_worksheet();
        west.set_name("west").unwrap();
        west.write_string(0, 0, "customer").unwrap();
        west.write_string(0, 1, "amount").unwrap();
        west.write_string(1, 0, "Ben").unwrap();
        west.write_number(1, 1, 80.0).unwrap();
    }
    workbook.save(path).unwrap();
}

fn sink(out: Rc<RefCell<Vec<String>>>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| {
        while let Ok(Some(r)) = ctx.read() {
            out.borrow_mut().push(r.to_string_lossy());
        }
    })
}

fn emit_json(records: &[&str]) -> Box<dyn FnOnce(&mut StageCtx)> {
    let records: Vec<String> = records.iter().map(|s| (*s).to_string()).collect();
    Box::new(move |ctx| {
        for rec in records {
            if ctx.write(Record::from(rec)).is_err() {
                break;
            }
        }
    })
}

fn run_write(records: &[&str], path: &Path, extra: &[&str]) -> Result<Vec<String>, String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit_json(records));
    let mut args = vec!["write".to_string(), path.display().to_string()];
    args.extend(extra.iter().map(|s| (*s).to_string()));
    let stage = b.add_stage(
        "EXCEL",
        StageRegistry::default()
            .create("EXCEL", args)
            .expect("EXCEL"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    b.run().map_err(|e| e.to_string())?;
    let result = collected.borrow().clone();
    Ok(result)
}

fn json_rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn registry_has_excel() {
    let reg = StageRegistry::default();
    assert!(reg.contains("EXCEL"));
    assert!(reg.contains("excel"));
}

#[test]
fn orders_sheet_is_json_rows() {
    let path = temp_path("orders");
    write_orders(&path);
    let spec = format!(
        "excel {} | spec $customer 1 / / next $amount next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann 120", "Ben 80", "Cam 200"]);
}

#[test]
fn examples_orders_xlsx_matches_csv_shape() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.xlsx");
    assert!(path.is_file(), "examples/orders.xlsx should be checked in");
    let spec = format!(
        "excel {} | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    assert_eq!(out, vec!["Ann spent 360", "Cam spent 400"]);
}

#[test]
fn sheet_by_name_and_index() {
    let path = temp_path("sheets");
    write_orders(&path);
    let by_name = run_spec_collect(&format!(
        "excel {} SHEET west | spec $customer 1",
        path.display()
    ));
    let by_index = run_spec_collect(&format!(
        "excel {} SHEET 2 | spec $customer 1",
        path.display()
    ));
    let first = run_spec_collect(&format!(
        "excel {} SHEET 1 | spec $customer 1",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(by_name, vec!["Ben"]);
    assert_eq!(by_index, vec!["Ben"]);
    assert_eq!(first, vec!["Ann", "Ben", "Cam"]);
}

#[test]
fn range_and_noheaders() {
    let path = temp_path("range");
    write_orders(&path);
    let ranged = run_spec_collect(&format!(
        "excel {} RANGE A1:B3 | spec $customer 1 / / next $amount next",
        path.display()
    ));
    let headless = run_spec_collect(&format!(
        "excel {} RANGE A2:B2 NOHEADERS | spec $col1 1 / / next $col2 next",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(ranged, vec!["Ann 120", "Ben 80"]);
    assert_eq!(headless, vec!["Ann 120"]);
}

#[test]
fn types_dates_nulls_and_nested_round_trip() {
    let path = temp_path("types");
    let _ = std::fs::remove_file(&path);
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "ok").unwrap();
    sheet.write_string(0, 1, "n").unwrap();
    sheet.write_string(0, 2, "label").unwrap();
    sheet.write_string(0, 3, "price").unwrap();
    sheet.write_string(0, 4, "when").unwrap();
    sheet.write_string(0, 5, "at").unwrap();
    sheet.write_string(0, 6, "missing").unwrap();
    sheet.write_boolean(1, 0, true).unwrap();
    sheet.write_number(1, 1, 3.0).unwrap();
    sheet.write_string(1, 2, "Ann").unwrap();
    sheet.write_number(1, 3, 1.5).unwrap();
    let date = ExcelDateTime::from_ymd(2026, 12, 2).unwrap();
    let date_fmt = Format::new().set_num_format("yyyy-mm-dd");
    sheet.write_with_format(1, 4, &date, &date_fmt).unwrap();
    let ts = ExcelDateTime::from_ymd(2026, 12, 2)
        .unwrap()
        .and_hms(15, 30, 0)
        .unwrap();
    let ts_fmt = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    sheet.write_with_format(1, 5, &ts, &ts_fmt).unwrap();
    workbook.save(&path).unwrap();

    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["ok"], true);
    assert_eq!(rows[0]["n"], 3);
    assert_eq!(rows[0]["label"], "Ann");
    assert_eq!(rows[0]["price"].as_f64(), Some(1.5));
    assert_eq!(rows[0]["when"], "2026-12-02");
    assert_eq!(rows[0]["at"], "2026-12-02T15:30:00");
    assert_eq!(rows[0]["missing"], Value::Null);
}

#[test]
fn write_nested_json_and_bool_round_trip() {
    let path = temp_path("nested");
    let _ = std::fs::remove_file(&path);
    run_write(
        &[r#"{"ok":true,"books":[{"title":"Dune","copies":3}],"meta":{"branch":"Harbor"},"note":null}"#],
        &path,
        &[],
    )
    .unwrap();
    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["ok"], true);
    assert_eq!(rows[0]["books"], r#"[{"title":"Dune","copies":3}]"#);
    assert_eq!(rows[0]["meta"], r#"{"branch":"Harbor"}"#);
    assert_eq!(rows[0]["note"], Value::Null);
}

#[test]
fn write_infers_first_seen_column_order() {
    let path = temp_path("order");
    let _ = std::fs::remove_file(&path);
    run_write(
        &[
            r#"{"customer":"Ann","amount":120}"#,
            r#"{"customer":"Ben","region":"West","amount":80}"#,
        ],
        &path,
        &[],
    )
    .unwrap();
    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    let keys: Vec<&str> = rows[0]
        .as_object()
        .unwrap()
        .keys()
        .map(|s| s.as_str())
        .collect();
    assert_eq!(keys, vec!["customer", "amount", "region"]);
    assert_eq!(rows[0]["region"], Value::Null);
    assert_eq!(rows[1]["region"], "West");
}

#[test]
fn write_copies_through_like_gt() {
    let path = temp_path("copy");
    let copied = run_write(&[r#"{"customer":"Ann"}"#], &path, &[]).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(copied, vec![r#"{"customer":"Ann"}"#]);
}

#[test]
fn write_empty_input_creates_workbook() {
    let path = temp_path("empty");
    let _ = std::fs::remove_file(&path);
    run_write(&[], &path, &[]).unwrap();
    assert!(path.is_file(), "empty WRITE should still create the file");
    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(out.is_empty());
}

#[test]
fn write_named_sheet() {
    let path = temp_path("named");
    let _ = std::fs::remove_file(&path);
    run_write(&[r#"{"customer":"Ann"}"#], &path, &["SHEET", "orders"]).unwrap();
    let out = run_spec_collect(&format!(
        "excel {} SHEET orders | spec $customer 1",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann"]);
}

#[test]
fn missing_file_fails() {
    let err = err_of("excel /no/such/portable-pipelines-excel.xlsx | hole");
    assert!(err.contains("file read"), "{err}");
}

#[test]
fn missing_sheet_fails() {
    let path = temp_path("missing-sheet");
    write_orders(&path);
    let err = err_of(&format!("excel {} SHEET nope | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("not found"), "{err}");
}

#[test]
fn invalid_range_fails() {
    let err = pipe_stages::check_stage_operands("EXCEL", "orders.xlsx RANGE nope")
        .unwrap()
        .unwrap_err();
    assert!(err.contains("invalid RANGE"), "{err}");
}

#[test]
fn must_be_first() {
    let path = temp_path("first");
    write_orders(&path);
    let err = err_of(&format!("literal x | excel {} | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("must be a first stage"), "{err}");
}

#[test]
fn write_must_not_be_first() {
    let path = temp_path("not-first");
    let err = err_of(&format!("excel write {} | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(
        err.to_ascii_lowercase().contains("must not be a first"),
        "{err}"
    );
}

#[test]
fn write_rejects_non_object() {
    let path = temp_path("plain");
    let err = err_of(&format!(
        "literal hello | excel write {} | hole",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("not a JSON object"), "{err}");
}

#[test]
fn csv_to_excel_to_json_matches_orders_csv() {
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    let outp = temp_path("orders-round");
    let _ = std::fs::remove_file(&outp);
    let spec = format!(
        "< {} | csv | excel write {} | hole",
        csv.display(),
        outp.display()
    );
    run_spec(&spec).unwrap();
    let from_excel = run_spec_collect(&format!("excel {}", outp.display()));
    let from_csv = run_spec_collect(&format!("< {} | csv", csv.display()));
    let _ = std::fs::remove_file(&outp);
    assert_eq!(from_excel, from_csv);
    assert_eq!(from_excel.len(), 3);
}

#[test]
fn write_passthrough_without_connected_output() {
    let path = temp_path("no-out");
    let _ = std::fs::remove_file(&path);
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    run_spec(&format!(
        "< {} | csv | excel write {} | hole",
        csv.display(),
        path.display()
    ))
    .unwrap();
    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.len(), 3);
}

#[test]
fn blank_and_duplicate_headers() {
    let path = temp_path("dup-hdr");
    let _ = std::fs::remove_file(&path);
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "qty").unwrap();
    sheet.write_string(0, 2, "qty").unwrap();
    sheet.write_number(1, 0, 1.0).unwrap();
    sheet.write_number(1, 1, 2.0).unwrap();
    sheet.write_number(1, 2, 3.0).unwrap();
    workbook.save(&path).unwrap();
    let out = run_spec_collect(&format!("excel {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["qty"], 1);
    assert_eq!(rows[0]["col2"], 2);
    assert_eq!(rows[0]["qty_2"], 3);
}
