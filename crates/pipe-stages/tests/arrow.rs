//! ARROW reader and writer: JSON object records from and to Arrow IPC.

#![cfg(feature = "arrow")]

use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arrow_array::builder::{Int32Builder, ListBuilder, MapBuilder, StringBuilder, StructBuilder};
use arrow_array::{
    ArrayRef, BinaryArray, BooleanArray, Date32Array, Decimal128Array, Float64Array, Int32Array,
    Int64Array, RecordBatch, StringArray, Time32SecondArray, TimestampMillisecondArray,
    TimestampSecondArray,
};
use arrow_ipc::writer::{FileWriter, IpcWriteOptions, StreamWriter};
use arrow_ipc::CompressionType;
use arrow_schema::{DataType, Field};
use pipe_core::{with_pipeline_message_sink, PipelineBuilder, Record, StageCtx};
use pipe_stages::{run_spec, StageRegistry};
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

fn temp_path(label: &str, ext: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "portable-pipelines-arrow-{label}-{}.{}",
        std::process::id(),
        ext
    ))
}

fn write_ipc_file(path: &Path, batch: RecordBatch) {
    let file = File::create(path).unwrap();
    let mut writer = FileWriter::try_new(file, &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
}

fn write_ipc_stream(path: &Path, batch: RecordBatch) {
    let file = File::create(path).unwrap();
    let mut writer = StreamWriter::try_new(file, &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
}

fn orders_batch() -> RecordBatch {
    RecordBatch::try_from_iter([
        (
            "customer",
            Arc::new(StringArray::from(vec!["Ann", "Ben", "Cam"])) as ArrayRef,
        ),
        (
            "amount",
            Arc::new(Int64Array::from(vec![120, 80, 200])) as ArrayRef,
        ),
        (
            "region",
            Arc::new(StringArray::from(vec!["East", "West", "East"])) as ArrayRef,
        ),
        ("qty", Arc::new(Int64Array::from(vec![3, 1, 2])) as ArrayRef),
    ])
    .unwrap()
}

fn write_orders_file(path: &Path) {
    write_ipc_file(path, orders_batch());
}

fn starts_with_arrow_magic(path: &Path) -> bool {
    let mut buf = [0u8; 6];
    File::open(path).unwrap().read_exact(&mut buf).unwrap();
    &buf == b"ARROW1"
}

fn sink(out: Rc<RefCell<Vec<String>>>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| {
        while let Ok(Some(r)) = ctx.read() {
            out.borrow_mut().push(r.to_string_lossy());
        }
    })
}

fn json_rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn by_customer(rows: &mut [Value]) {
    rows.sort_by(|a, b| a["customer"].as_str().cmp(&b["customer"].as_str()));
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
        "ARROW",
        StageRegistry::default()
            .create("ARROW", args)
            .expect("ARROW"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    b.run().map_err(|e| e.to_string())?;
    let copied = collected.borrow().clone();
    Ok(copied)
}

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "portable-pipelines-arrow-dir-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn one_customer_batch(customer: &str) -> RecordBatch {
    RecordBatch::try_from_iter([(
        "customer",
        Arc::new(StringArray::from(vec![customer])) as ArrayRef,
    )])
    .unwrap()
}

fn arrow_field_type(path: &Path, name: &str) -> DataType {
    let file = File::open(path).unwrap();
    let reader = arrow_ipc::reader::FileReader::try_new(file, None).unwrap();
    reader
        .schema()
        .field_with_name(name)
        .unwrap()
        .data_type()
        .clone()
}

#[test]
fn registry_has_arrow() {
    let reg = StageRegistry::default();
    assert!(reg.contains("ARROW"));
    assert!(reg.contains("arrow"));
}

#[test]
fn orders_file_is_json_rows() {
    let path = temp_path("orders", "arrow");
    write_orders_file(&path);
    let spec = format!(
        "arrow {} | spec $customer 1 / / next $amount next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann 120", "Ben 80", "Cam 200"]);
}

#[test]
fn examples_orders_arrow_matches_csv_shape() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.arrow");
    assert!(path.is_file(), "examples/orders.arrow should be checked in");
    let spec = format!(
        "arrow {} | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    assert_eq!(out, vec!["Ann spent 360", "Cam spent 400"]);
}

#[test]
fn ipc_file_round_trip() {
    let path = temp_path("file-rt", "arrow");
    run_write(&[r#"{"customer":"Ann","qty":3}"#], &path, &[]).unwrap();
    assert!(starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec![r#"{"customer":"Ann","qty":3}"#]);
}

#[test]
fn ipc_stream_round_trip() {
    let path = temp_path("stream-rt", "arrows");
    run_write(&[r#"{"customer":"Ann","qty":3}"#], &path, &["STREAM"]).unwrap();
    assert!(!starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec![r#"{"customer":"Ann","qty":3}"#]);
}

#[test]
fn feather_file_reads() {
    let path = temp_path("feather", "feather");
    write_orders_file(&path);
    let spec = format!("arrow {} | spec $customer 1", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
}

#[test]
fn auto_detects_stream_saved_as_arrow() {
    let path = temp_path("stream-as-arrow", "arrow");
    write_ipc_stream(&path, orders_batch());
    assert!(!starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {} | spec $customer 1", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
}

#[test]
fn auto_detects_file_saved_as_arrows() {
    let path = temp_path("file-as-arrows", "arrows");
    write_ipc_file(&path, orders_batch());
    assert!(starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {} | spec $customer 1", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
}

#[test]
fn types_nulls_and_binary() {
    let path = temp_path("types", "arrow");
    let batch = RecordBatch::try_from_iter_with_nullable([
        (
            "ok",
            Arc::new(BooleanArray::from(vec![Some(true), Some(false), None])) as ArrayRef,
            true,
        ),
        (
            "n",
            Arc::new(Int32Array::from(vec![Some(3), None, Some(-1)])) as ArrayRef,
            true,
        ),
        (
            "label",
            Arc::new(StringArray::from(vec![Some("Ann"), None, Some("Cam")])) as ArrayRef,
            true,
        ),
        (
            "blob",
            Arc::new(BinaryArray::from(vec![
                Some(b"Man".as_ref()),
                None,
                Some(b"a".as_ref()),
            ])) as ArrayRef,
            true,
        ),
    ])
    .unwrap();
    write_ipc_file(&path, batch);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = json_rows(&out);
    assert_eq!(rows[0]["ok"], true);
    assert_eq!(rows[0]["n"], 3);
    assert_eq!(rows[0]["label"], "Ann");
    assert_eq!(rows[0]["blob"], "TWFu");
    assert_eq!(rows[1]["ok"], false);
    assert_eq!(rows[1]["n"], Value::Null);
    assert_eq!(rows[1]["label"], Value::Null);
    assert_eq!(rows[1]["blob"], Value::Null);
    assert_eq!(rows[2]["ok"], Value::Null);
    assert_eq!(rows[2]["n"], -1);
    assert_eq!(rows[2]["blob"], "YQ==");
}

#[test]
fn nested_struct_list_and_map() {
    let path = temp_path("nested", "arrow");
    let mut books = ListBuilder::new(StructBuilder::from_fields(
        vec![
            Field::new("title", DataType::Utf8, false),
            Field::new("copies", DataType::Int32, false),
        ],
        4,
    ));
    for (title, copies) in [("Dune", 3), ("Emma", 1)] {
        let s = books.values();
        s.field_builder::<StringBuilder>(0)
            .unwrap()
            .append_value(title);
        s.field_builder::<Int32Builder>(1)
            .unwrap()
            .append_value(copies);
        s.append(true);
    }
    books.append(true);
    for (title, copies) in [("Sula", 2), ("Kindred", 4)] {
        let s = books.values();
        s.field_builder::<StringBuilder>(0)
            .unwrap()
            .append_value(title);
        s.field_builder::<Int32Builder>(1)
            .unwrap()
            .append_value(copies);
        s.append(true);
    }
    books.append(true);
    let branch = StringArray::from(vec!["Downtown", "Harbor"]);
    let mut map_builder = MapBuilder::new(None, StringBuilder::new(), Int32Builder::new());
    map_builder.keys().append_value("east");
    map_builder.values().append_value(1);
    map_builder.keys().append_value("west");
    map_builder.values().append_value(2);
    map_builder.append(true).unwrap();
    map_builder.keys().append_value("north");
    map_builder.values().append_value(9);
    map_builder.append(true).unwrap();
    let counts = map_builder.finish();
    let batch = RecordBatch::try_from_iter([
        ("branch", Arc::new(branch) as ArrayRef),
        ("books", Arc::new(books.finish()) as ArrayRef),
        ("counts", Arc::new(counts) as ArrayRef),
    ])
    .unwrap();
    write_ipc_file(&path, batch);
    let titles = run_spec_collect(&format!("arrow {} | spec $books.0.title 1", path.display()));
    let east = run_spec_collect(&format!("arrow {} | spec $counts.east 1", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(titles, vec!["Dune", "Sula"]);
    assert_eq!(east, vec!["1", ""]);
}

#[test]
fn column_selection_missing_is_null() {
    let path = temp_path("select", "arrow");
    write_orders_file(&path);
    let spec = format!("arrow {} $customer $missing $qty", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let v: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["customer"], "Ann");
    assert_eq!(v["qty"], 3);
    assert_eq!(v["missing"], Value::Null);
    assert!(v.get("amount").is_none());
    assert_eq!(out.len(), 3);
}

#[test]
fn decimals_integer_or_string() {
    let path = temp_path("dec", "arrow");
    let values = Decimal128Array::from(vec![12000_i128, 1250, 99])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([("price", Arc::new(values) as ArrayRef)]).unwrap();
    write_ipc_file(&path, batch);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["price"], 120);
    assert_eq!(rows[1]["price"], Value::String("12.50".into()));
    assert_eq!(rows[2]["price"], Value::String("0.99".into()));
}

fn crate_unix(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> i64 {
    fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
        let mut y = year;
        let m = month as i32;
        if m <= 2 {
            y -= 1;
        }
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as u32;
        let mp = if m > 2 { m - 3 } else { m + 9 } as u32;
        let doy = (153 * mp + 2) / 5 + day as u32 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era as i64 * 146097 + doe as i64 - 719468
    }
    days_from_civil(year, month, day) * 86400
        + hour as i64 * 3600
        + minute as i64 * 60
        + second as i64
}

#[test]
fn timestamps_dates_and_times() {
    let path = temp_path("ts", "arrow");
    let dt_secs = crate_unix(2026, 12, 2, 21, 4, 0);
    let ts = TimestampSecondArray::from(vec![dt_secs]).with_timezone("+00:00");
    let ts_ms = TimestampMillisecondArray::from(vec![dt_secs * 1000 + 123]);
    let dates = Date32Array::from(vec![0]);
    let times = Time32SecondArray::from(vec![7 * 3600 + 4 * 60 + 5]);
    let batch = RecordBatch::try_from_iter([
        ("when", Arc::new(ts) as ArrayRef),
        ("when_ms", Arc::new(ts_ms) as ArrayRef),
        ("day", Arc::new(dates) as ArrayRef),
        ("clock", Arc::new(times) as ArrayRef),
    ])
    .unwrap();
    write_ipc_file(&path, batch);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let v: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["when"], "2026-12-02T21:04:00Z");
    assert_eq!(v["when_ms"], "2026-12-02T21:04:00.123Z");
    assert_eq!(v["day"], "1970-01-01");
    assert_eq!(v["clock"], "07:04:05");
}

#[test]
fn nan_and_infinite_float_are_null_with_one_note() {
    let path = temp_path("nan", "arrow");
    let batch = RecordBatch::try_from_iter([(
        "x",
        Arc::new(Float64Array::from(vec![
            1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ])) as ArrayRef,
    )])
    .unwrap();
    write_ipc_file(&path, batch);
    let spec = format!("arrow {} | hole", path.display());
    let sink = Rc::new(RefCell::new(Vec::new()));
    let result = with_pipeline_message_sink(sink.clone(), || run_spec(&spec));
    let _ = std::fs::remove_file(&path);
    result.unwrap();
    let notes = sink.borrow().clone();
    let joined = notes.join("\n");
    assert!(joined.contains("NaN or infinite"), "{joined:?}");
    assert_eq!(
        notes
            .iter()
            .filter(|n| n.contains("NaN or infinite"))
            .count(),
        1
    );
}

#[test]
fn missing_file_matches_lt() {
    let err = err_of("arrow /no/such/portable-pipelines-arrow.arrow | hole");
    assert!(
        err.contains("file read") || err.contains("No such") || err.contains("cannot find"),
        "{err}"
    );
}

#[test]
fn invalid_file_fails() {
    let path = temp_path("junk", "arrow");
    std::fs::write(&path, b"not arrow").unwrap();
    let spec = format!("arrow {} | hole", path.display());
    let err = err_of(&spec);
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("file read"), "{err}");
}

#[test]
fn must_be_first() {
    let path = temp_path("first", "arrow");
    write_orders_file(&path);
    let spec = format!("literal x | arrow {} | hole", path.display());
    let err = err_of(&spec);
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("must be a first stage"), "{err}");
}

#[test]
fn write_each_compression_round_trips() {
    let rec = r#"{"customer":"Ann","qty":3}"#;
    for codec in ["LZ4", "ZSTD", "UNCOMPRESSED"] {
        let path = temp_path(&format!("w-{codec}"), "arrow");
        run_write(&[rec], &path, &[codec]).unwrap();
        assert!(starts_with_arrow_magic(&path), "{codec}");
        let out = run_spec_collect(&format!("arrow {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(out, vec![rec], "{codec}");
    }
}

#[test]
fn write_lz4_stream_round_trips() {
    let rec = r#"{"customer":"Ann","qty":3}"#;
    let path = temp_path("lz4-stream", "arrows");
    run_write(&[rec], &path, &["LZ4", "STREAM"]).unwrap();
    assert!(!starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec![rec]);
}

#[test]
fn write_uncompressed_is_the_default() {
    let path = temp_path("default-plain", "arrow");
    run_write(&[r#"{"n":1}"#], &path, &[]).unwrap();
    assert!(starts_with_arrow_magic(&path));
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec![r#"{"n":1}"#]);
}

#[test]
fn write_copies_through_like_gt() {
    let path = temp_path("copy", "arrow");
    let copied = run_write(&[r#"{"customer":"Ann"}"#], &path, &[]).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(copied, vec![r#"{"customer":"Ann"}"#]);
}

#[test]
fn write_nulls_missing_and_extra_fields() {
    let path = temp_path("nulls", "arrow");
    let copied = run_write(
        &[
            r#"{"customer":"Ann","note":null,"qty":3}"#,
            r#"{"customer":"Ben","extra":true}"#,
        ],
        &path,
        &[],
    )
    .unwrap();
    assert_eq!(copied.len(), 2);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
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
fn write_type_mismatch_names_field_record_and_types() {
    let path = temp_path("mismatch", "arrow");
    let err = run_write(&[r#"{"qty":1}"#, r#"{"qty":"x"}"#], &path, &[]).unwrap_err();
    let _ = std::fs::remove_file(&path);
    let lower = err.to_ascii_lowercase();
    assert!(err.contains("$qty"), "{err}");
    assert!(err.contains("record 2"), "{err}");
    assert!(lower.contains("string"), "{err}");
    assert!(lower.contains("integer"), "{err}");
}

#[test]
fn write_integer_then_float_promotes_to_float() {
    let path = temp_path("int-then-float", "arrow");
    run_write(&[r#"{"qty":1}"#, r#"{"qty":1.5}"#], &path, &[]).unwrap();
    assert_eq!(arrow_field_type(&path, "qty"), DataType::Float64);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["qty"].as_f64(), Some(1.0));
    assert_eq!(rows[1]["qty"].as_f64(), Some(1.5));
}

#[test]
fn write_float_then_integer_writes_integers_as_floats() {
    let path = temp_path("float-then-int", "arrow");
    run_write(&[r#"{"qty":1.5}"#, r#"{"qty":3}"#], &path, &[]).unwrap();
    assert_eq!(arrow_field_type(&path, "qty"), DataType::Float64);
    let out = run_spec_collect(&format!("arrow {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["qty"].as_f64(), Some(1.5));
    assert_eq!(rows[1]["qty"].as_f64(), Some(3.0));
}

#[test]
fn write_float_after_flushed_integer_suggests_decimals() {
    let path = temp_path("float-after-flush", "arrow");
    let mut rows: Vec<String> = (0..1024).map(|i| format!(r#"{{"qty":{i}}}"#)).collect();
    rows.push(r#"{"qty":1.5}"#.to_string());
    let refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    let err = run_write(&refs, &path, &[]).unwrap_err();
    let _ = std::fs::remove_file(&path);
    let lower = err.to_ascii_lowercase();
    assert!(err.contains("$qty"), "{err}");
    assert!(err.contains("record 1025"), "{err}");
    assert!(lower.contains("float"), "{err}");
    assert!(lower.contains("integer"), "{err}");
    assert!(lower.contains("decimal"), "{err}");
}

#[test]
fn csv_to_arrow_to_json_matches_orders_csv() {
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    let outp = temp_path("orders-round", "arrow");
    let spec = format!(
        "< {} | csv | arrow write {} | hole",
        csv.display(),
        outp.display()
    );
    run_spec(&spec).unwrap();
    let from_arrow = run_spec_collect(&format!("arrow {}", outp.display()));
    let from_csv = run_spec_collect(&format!("< {} | csv", csv.display()));
    let _ = std::fs::remove_file(&outp);
    assert_eq!(from_arrow, from_csv);
    assert_eq!(from_arrow.len(), 3);
    let v: Value = serde_json::from_str(&from_arrow[0]).unwrap();
    assert_eq!(v["customer"], "Ann");
    assert_eq!(v["qty"], 3);
}

#[test]
fn write_must_not_be_first() {
    let path = temp_path("not-first", "arrow");
    let err = err_of(&format!("arrow write {} | hole", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(
        err.to_ascii_lowercase().contains("must not be a first"),
        "{err}"
    );
}

#[test]
fn write_rejects_non_object() {
    let path = temp_path("plain", "arrow");
    let err = err_of(&format!(
        "literal hello | arrow write {} | hole",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("not a JSON object"), "{err}");
}

#[test]
fn folder_reads_arrow_feather_and_ipc() {
    let dir = temp_dir("mixed-ext");
    write_ipc_file(&dir.join("a.arrow"), one_customer_batch("Ann"));
    write_ipc_file(&dir.join("b.feather"), one_customer_batch("Ben"));
    write_ipc_file(&dir.join("c.ipc"), one_customer_batch("Cam"));
    write_ipc_file(&dir.join("skip.arrows"), one_customer_batch("Dot"));
    let out = run_spec_collect(&format!("arrow {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rows = json_rows(&out);
    by_customer(&mut rows);
    assert_eq!(rows.len(), 3, "{out:?}");
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[1]["customer"], "Ben");
    assert_eq!(rows[2]["customer"], "Cam");
}

#[test]
fn folder_skips_housekeeping_files() {
    let dir = temp_dir("housekeeping");
    write_ipc_file(&dir.join("keep.arrow"), one_customer_batch("Ann"));
    std::fs::write(dir.join("_SUCCESS"), b"").unwrap();
    std::fs::write(dir.join("keep.arrow.crc"), b"not arrow").unwrap();
    let hidden = dir.join("_temporary");
    std::fs::create_dir(&hidden).unwrap();
    write_ipc_file(&hidden.join("skip.arrow"), one_customer_batch("Zed"));
    write_ipc_file(&dir.join(".hidden.arrow"), one_customer_batch("Dot"));
    let out = run_spec_collect(&format!("arrow {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 1, "{out:?}");
    assert_eq!(rows[0]["customer"], "Ann");
}

#[test]
fn empty_folder_fails_clearly() {
    let dir = temp_dir("empty");
    std::fs::write(dir.join("_SUCCESS"), b"").unwrap();
    let err = err_of(&format!("arrow {} | hole", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(err.contains("no Arrow files"), "{err}");
}

#[test]
fn folder_hive_partition_and_column_select() {
    let dir = temp_dir("hive");
    let east = dir.join("region=East");
    let west = dir.join("region=West");
    std::fs::create_dir(&east).unwrap();
    std::fs::create_dir(&west).unwrap();
    write_ipc_file(&east.join("ann.arrow"), one_customer_batch("Ann"));
    write_ipc_file(&west.join("ben.ipc"), one_customer_batch("Ben"));
    let out = run_spec_collect(&format!("arrow {} $customer $region", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rows = json_rows(&out);
    by_customer(&mut rows);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["region"], "East");
    assert!(rows[0].get("qty").is_none());
    assert_eq!(rows[1]["customer"], "Ben");
    assert_eq!(rows[1]["region"], "West");
}

#[test]
fn folder_file_column_wins_over_partition_path() {
    let dir = temp_dir("file-wins");
    let part = dir.join("region=West");
    std::fs::create_dir(&part).unwrap();
    write_ipc_file(
        &part.join("rows.arrow"),
        RecordBatch::try_from_iter([
            (
                "customer",
                Arc::new(StringArray::from(vec!["Ann"])) as ArrayRef,
            ),
            (
                "region",
                Arc::new(StringArray::from(vec!["East"])) as ArrayRef,
            ),
        ])
        .unwrap(),
    );
    let out = run_spec_collect(&format!("arrow {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["region"], "East");
}

#[test]
fn folder_hive_default_partition_is_null() {
    let dir = temp_dir("hive-default");
    let part = dir.join("region=__HIVE_DEFAULT_PARTITION__");
    std::fs::create_dir(&part).unwrap();
    write_ipc_file(&part.join("rows.feather"), one_customer_batch("Ann"));
    let out = run_spec_collect(&format!("arrow {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["region"], Value::Null);
}

#[test]
fn take_stops_after_one_from_builder() {
    let path = temp_path("take", "arrow");
    write_orders_file(&path);
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage(
        "ARROW",
        StageRegistry::default()
            .create("ARROW", vec![path.display().to_string()])
            .expect("ARROW"),
    );
    let take = b.add_stage(
        "TAKE",
        StageRegistry::default()
            .create("TAKE", vec!["1".into()])
            .expect("TAKE"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, take);
    b.connect_primary(take, sink_p);
    b.run().unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(collected.borrow().len(), 1);
    let v: Value = serde_json::from_str(&collected.borrow()[0]).unwrap();
    assert_eq!(v["customer"], "Ann");
}

#[test]
fn compressed_file_from_ipc_writer_reads() {
    let path = temp_path("lz4-direct", "arrow");
    let options = IpcWriteOptions::default()
        .try_with_compression(Some(CompressionType::LZ4_FRAME))
        .unwrap();
    let file = File::create(&path).unwrap();
    let batch = orders_batch();
    let mut writer = FileWriter::try_new_with_options(file, &batch.schema(), options).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    let out = run_spec_collect(&format!("arrow {} | spec $customer 1", path.display()));
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
}
