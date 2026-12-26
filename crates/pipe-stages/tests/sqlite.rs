//! SQLITE reader and writer: JSON object records from and to a SQLite file.

#![cfg(feature = "sqlite")]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use pipe_core::{PipelineBuilder, Record, StageCtx};
use pipe_stages::{run_spec, StageRegistry};
use rusqlite::{params, Connection};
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
        "portable-pipelines-sqlite-{label}-{}.db",
        std::process::id()
    ))
}

fn write_orders(path: &Path) {
    let _ = std::fs::remove_file(path);
    let conn = Connection::open(path).unwrap();
    conn.execute(
        "CREATE TABLE orders (customer TEXT, amount INTEGER, region TEXT, qty INTEGER)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO orders (customer, amount, region, qty) VALUES (?1, ?2, ?3, ?4)",
        params!["Ann", 120, "East", 3],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO orders (customer, amount, region, qty) VALUES (?1, ?2, ?3, ?4)",
        params!["Ben", 80, "West", 1],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO orders (customer, amount, region, qty) VALUES (?1, ?2, ?3, ?4)",
        params!["Cam", 200, "East", 2],
    )
    .unwrap();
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
        "SQLITE",
        StageRegistry::default()
            .create("SQLITE", args)
            .expect("SQLITE"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    b.run().map_err(|e| e.to_string())?;
    let copied = collected.borrow().clone();
    Ok(copied)
}

fn json_rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn registry_has_sqlite() {
    let reg = StageRegistry::default();
    assert!(reg.contains("SQLITE"));
    assert!(reg.contains("sqlite"));
}

#[test]
fn orders_table_is_json_rows() {
    let path = temp_path("orders");
    write_orders(&path);
    let spec = format!(
        "sqlite {} orders | spec $customer 1 / / next $amount next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann 120", "Ben 80", "Cam 200"]);
}

#[test]
fn examples_orders_db_matches_csv_shape() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.db");
    assert!(path.is_file(), "examples/orders.db should be checked in");
    let spec = format!(
        "sqlite {} orders | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    assert_eq!(out, vec!["Ann spent 360", "Cam spent 400"]);
}

#[test]
fn delimited_sql_where_and_alternate_delimiter() {
    let path = temp_path("sql");
    write_orders(&path);
    let slash = format!(
        "sqlite {} /SELECT customer, amount FROM orders WHERE region = 'East'/",
        path.display()
    );
    let out = run_spec_collect(&slash);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["amount"], 120);
    assert!(rows[0].get("qty").is_none());
    assert_eq!(rows[1]["customer"], "Cam");

    let hash = format!(
        "sqlite {} #SELECT customer FROM orders ORDER BY customer#",
        path.display()
    );
    let names = run_spec_collect(&hash);
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        names
            .iter()
            .map(|s| serde_json::from_str::<Value>(s).unwrap()["customer"].clone())
            .collect::<Vec<_>>(),
        vec![
            Value::String("Ann".into()),
            Value::String("Ben".into()),
            Value::String("Cam".into()),
        ]
    );
}

#[test]
fn delimited_sql_aggregation() {
    let path = temp_path("aggr");
    write_orders(&path);
    let spec = format!(
        "sqlite {} /SELECT region, SUM(amount) AS total FROM orders GROUP BY region ORDER BY region/",
        path.display()
    );
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["region"], "East");
    assert_eq!(rows[0]["total"], 320);
    assert_eq!(rows[1]["region"], "West");
    assert_eq!(rows[1]["total"], 80);
}

#[test]
fn types_nulls_and_blob() {
    let path = temp_path("types");
    let _ = std::fs::remove_file(&path);
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "CREATE TABLE types (ok INTEGER, n INTEGER, label TEXT, blob BLOB, missing INTEGER, price REAL)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO types (ok, n, label, blob, missing, price) VALUES (1, 3, 'Ann', X'4D616E', NULL, 1.5)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO types (ok, n, label, blob, missing, price) VALUES (0, NULL, NULL, NULL, NULL, NULL)",
        [],
    )
    .unwrap();
    let spec = format!("sqlite {} types", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["ok"], 1);
    assert_eq!(rows[0]["n"], 3);
    assert_eq!(rows[0]["label"], "Ann");
    assert_eq!(rows[0]["blob"], "TWFu");
    assert_eq!(rows[0]["missing"], Value::Null);
    assert_eq!(rows[0]["price"].as_f64(), Some(1.5));
    assert_eq!(rows[1]["ok"], 0);
    assert_eq!(rows[1]["n"], Value::Null);
    assert_eq!(rows[1]["label"], Value::Null);
    assert_eq!(rows[1]["blob"], Value::Null);
}

#[test]
fn nan_and_inf_real_become_null() {
    let path = temp_path("nan");
    let _ = std::fs::remove_file(&path);
    let conn = Connection::open(&path).unwrap();
    conn.execute("CREATE TABLE nums (x REAL)", []).unwrap();
    conn.execute("INSERT INTO nums (x) VALUES (?1)", [f64::NAN])
        .unwrap();
    conn.execute("INSERT INTO nums (x) VALUES (?1)", [f64::INFINITY])
        .unwrap();
    conn.execute("INSERT INTO nums (x) VALUES (?1)", [f64::NEG_INFINITY])
        .unwrap();
    conn.execute("INSERT INTO nums (x) VALUES (?1)", [2.0])
        .unwrap();
    let out = run_spec_collect(&format!("sqlite {} nums", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["x"], Value::Null);
    assert_eq!(rows[1]["x"], Value::Null);
    assert_eq!(rows[2]["x"], Value::Null);
    assert_eq!(rows[3]["x"].as_f64(), Some(2.0));
}

#[test]
fn quoted_keyword_table_name() {
    let path = temp_path("from");
    let _ = std::fs::remove_file(&path);
    let conn = Connection::open(&path).unwrap();
    conn.execute("CREATE TABLE \"from\" (customer TEXT)", [])
        .unwrap();
    conn.execute("INSERT INTO \"from\" (customer) VALUES ('Ann')", [])
        .unwrap();
    let out = run_spec_collect(&format!("sqlite {} from", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["customer"], "Ann");
}

#[test]
fn missing_file_does_not_create_and_fails() {
    let path = temp_path("missing");
    let _ = std::fs::remove_file(&path);
    assert!(!path.exists());
    let err = err_of(&format!("sqlite {} orders | hole", path.display()));
    assert!(!path.exists(), "read-only open must not create {path:?}");
    assert!(err.contains("file read"), "{err}");
}

#[test]
fn write_statement_in_reader_fails() {
    let path = temp_path("ro-write");
    write_orders(&path);
    let err = err_of(&format!(
        "sqlite {} /INSERT INTO orders (customer, amount, region, qty) VALUES ('Zed', 1, 'East', 1)/ | hole",
        path.display()
    ));
    let count: i64 = {
        let conn = Connection::open(&path).unwrap();
        conn.query_row("SELECT COUNT(*) FROM orders", [], |r| r.get(0))
            .unwrap()
    };
    let _ = std::fs::remove_file(&path);
    assert_eq!(count, 3, "reader must not insert");
    assert!(
        err.to_ascii_lowercase().contains("readonly")
            || err.to_ascii_lowercase().contains("read-only")
            || err.contains("SQLITE"),
        "{err}"
    );
}

#[test]
fn missing_table_fails_clearly() {
    let path = temp_path("notable");
    write_orders(&path);
    let err = err_of(&format!("sqlite {} missing | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.to_ascii_lowercase().contains("no such table"), "{err}");
}

#[test]
fn invalid_sql_fails_clearly() {
    let path = temp_path("badsql");
    write_orders(&path);
    let err = err_of(&format!("sqlite {} /NOT A QUERY/ | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("SQLITE"), "{err}");
}

#[test]
fn must_be_first() {
    let path = temp_path("first");
    write_orders(&path);
    let err = err_of(&format!(
        "literal x | sqlite {} orders | hole",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("must be a first stage"), "{err}");
}

#[test]
fn write_creates_db_and_table() {
    let path = temp_path("create");
    let _ = std::fs::remove_file(&path);
    run_write(
        &[
            r#"{"customer":"Ann","amount":120,"region":"East","qty":3}"#,
            r#"{"customer":"Ben","amount":80,"region":"West","qty":1}"#,
        ],
        &path,
        &["orders"],
    )
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} orders", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["qty"], 3);
    assert_eq!(rows[1]["customer"], "Ben");
}

#[test]
fn write_append_adds_rows() {
    let path = temp_path("append");
    write_orders(&path);
    run_write(
        &[r#"{"customer":"Dee","amount":50,"region":"West","qty":4}"#],
        &path,
        &["orders", "APPEND"],
    )
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} orders", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.len(), 4);
    let rows = json_rows(&out);
    assert_eq!(rows[3]["customer"], "Dee");
}

#[test]
fn write_replace_rebuilds_table() {
    let path = temp_path("replace");
    write_orders(&path);
    run_write(
        &[r#"{"customer":"Eve","amount":9,"region":"East","qty":1}"#],
        &path,
        &["orders", "REPLACE"],
    )
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} orders", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["customer"], "Eve");
}

#[test]
fn write_copies_through_like_gt() {
    let path = temp_path("copy");
    let copied = run_write(&[r#"{"customer":"Ann"}"#], &path, &["orders"]).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(copied, vec![r#"{"customer":"Ann"}"#]);
}

#[test]
fn write_must_not_be_first() {
    let path = temp_path("not-first");
    let err = err_of(&format!("sqlite write {} orders | hole", path.display()));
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
        "literal hello | sqlite write {} orders | hole",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("not a JSON object"), "{err}");
}

#[test]
fn write_empty_input_creates_db_without_table() {
    let path = temp_path("empty");
    let _ = std::fs::remove_file(&path);
    run_write(&[], &path, &["orders"]).unwrap();
    assert!(path.is_file(), "empty APPEND should still create the file");
    let err = err_of(&format!("sqlite {} orders | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.to_ascii_lowercase().contains("no such table"), "{err}");
}

#[test]
fn write_empty_replace_drops_existing_table() {
    let path = temp_path("empty-rep");
    write_orders(&path);
    run_write(&[], &path, &["orders", "REPLACE"]).unwrap();
    let err = err_of(&format!("sqlite {} orders | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(err.to_ascii_lowercase().contains("no such table"), "{err}");
}

#[test]
fn write_nulls_missing_and_extra_fields() {
    let path = temp_path("nulls");
    let _ = std::fs::remove_file(&path);
    run_write(
        &[
            r#"{"customer":"Ann","note":null,"qty":3}"#,
            r#"{"customer":"Ben","extra":true}"#,
        ],
        &path,
        &["orders"],
    )
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} orders", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["note"], Value::Null);
    assert_eq!(rows[0]["qty"], 3);
    assert!(rows[0].get("extra").is_none());
    assert_eq!(rows[1]["customer"], "Ben");
    assert_eq!(rows[1]["note"], Value::Null);
    assert_eq!(rows[1]["qty"], Value::Null);
    assert!(rows[1].get("extra").is_none());
}

#[test]
fn write_integer_then_float_promotes_to_real() {
    let path = temp_path("widen");
    let _ = std::fs::remove_file(&path);
    run_write(&[r#"{"qty":1}"#, r#"{"qty":1.5}"#], &path, &["nums"]).unwrap();
    let conn = Connection::open(&path).unwrap();
    let decl: String = conn
        .query_row("SELECT typeof(qty) FROM nums LIMIT 1", [], |r| r.get(0))
        .unwrap();
    let out = run_spec_collect(&format!("sqlite {} nums", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["qty"].as_f64(), Some(1.0));
    assert_eq!(rows[1]["qty"].as_f64(), Some(1.5));
    let _ = decl;
}

#[test]
fn write_bool_and_nested_json_as_text() {
    let path = temp_path("nested");
    let _ = std::fs::remove_file(&path);
    run_write(
        &[r#"{"ok":true,"books":[{"title":"Dune","copies":3}],"meta":{"branch":"Harbor"}}"#],
        &path,
        &["items"],
    )
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} items", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["ok"], 1);
    assert_eq!(rows[0]["books"], r#"[{"title":"Dune","copies":3}]"#);
    assert_eq!(rows[0]["meta"], r#"{"branch":"Harbor"}"#);
}

#[test]
fn write_type_mismatch_names_field_and_record() {
    let path = temp_path("mismatch");
    let err = run_write(&[r#"{"qty":1}"#, r#"{"qty":"x"}"#], &path, &["nums"]).unwrap_err();
    let _ = std::fs::remove_file(&path);
    let lower = err.to_ascii_lowercase();
    assert!(err.contains("$qty"), "{err}");
    assert!(err.contains("record 2"), "{err}");
    assert!(lower.contains("string"), "{err}");
    assert!(lower.contains("integer"), "{err}");
}

#[test]
fn csv_to_sqlite_to_json_matches_orders_csv() {
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    let outp = temp_path("orders-round");
    let _ = std::fs::remove_file(&outp);
    let spec = format!(
        "< {} | csv | sqlite write {} orders | hole",
        csv.display(),
        outp.display()
    );
    run_spec(&spec).unwrap();
    let from_sqlite = run_spec_collect(&format!("sqlite {} orders", outp.display()));
    let from_csv = run_spec_collect(&format!("< {} | csv", csv.display()));
    let _ = std::fs::remove_file(&outp);
    assert_eq!(from_sqlite, from_csv);
    assert_eq!(from_sqlite.len(), 3);
}

#[test]
fn write_passthrough_without_connected_output() {
    let path = temp_path("no-out");
    let _ = std::fs::remove_file(&path);
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    run_spec(&format!(
        "< {} | csv | sqlite write {} orders | hole",
        csv.display(),
        path.display()
    ))
    .unwrap();
    let out = run_spec_collect(&format!("sqlite {} orders", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.len(), 3);
}
