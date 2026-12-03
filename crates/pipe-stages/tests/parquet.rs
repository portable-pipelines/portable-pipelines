//! PARQUET reader and writer: JSON object records from and to a columnar file.

#![cfg(feature = "parquet")]

use std::cell::RefCell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use arrow_array::builder::{Int32Builder, ListBuilder, MapBuilder, StringBuilder, StructBuilder};
use arrow_array::{
    ArrayRef, BinaryArray, BooleanArray, Date32Array, Decimal128Array, Float64Array, Int32Array,
    Int64Array, RecordBatch, StringArray, Time32SecondArray, TimestampMillisecondArray,
    TimestampSecondArray,
};
use arrow_schema::{DataType, Field};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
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

fn temp_path(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "portable-pipelines-parquet-{label}-{}.parquet",
        std::process::id()
    ))
}

fn write_batch(path: &Path, batch: RecordBatch, max_row_group: Option<usize>) {
    let file = File::create(path).unwrap();
    let mut props = WriterProperties::builder().set_compression(Compression::SNAPPY);
    if let Some(n) = max_row_group {
        props = props.set_max_row_group_row_count(Some(n));
    }
    let mut writer = ArrowWriter::try_new(file, batch.schema(), Some(props.build())).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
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

fn write_orders(path: &Path) {
    write_batch(path, orders_batch(), None);
}

fn sink(out: Rc<RefCell<Vec<String>>>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| {
        while let Ok(Some(r)) = ctx.read() {
            out.borrow_mut().push(r.to_string_lossy());
        }
    })
}

#[test]
fn registry_has_parquet() {
    let reg = StageRegistry::default();
    assert!(reg.contains("PARQUET"));
    assert!(reg.contains("parquet"));
}

#[test]
fn orders_file_is_json_rows() {
    let path = temp_path("orders");
    write_orders(&path);
    let spec = format!(
        "parquet {} | spec $customer 1 / / next $amount next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann 120", "Ben 80", "Cam 200"]);
}

#[test]
fn examples_orders_parquet_matches_csv_shape() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.parquet");
    assert!(
        path.is_file(),
        "examples/orders.parquet should be checked in"
    );
    let spec = format!(
        "parquet {} | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next",
        path.display()
    );
    let out = run_spec_collect(&spec);
    assert_eq!(out, vec!["Ann spent 360", "Cam spent 400"]);
}

#[test]
fn types_nulls_and_binary() {
    let path = temp_path("types");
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
    write_batch(&path, batch, None);
    let spec = format!("parquet {}", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = out
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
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
    let path = temp_path("nested");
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
    write_batch(&path, batch, None);
    let spec = format!("parquet {} | spec $books.0.title 1", path.display());
    let titles = run_spec_collect(&spec);
    let spec = format!("parquet {} | spec $counts.east 1", path.display());
    let east = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(titles, vec!["Dune", "Sula"]);
    assert_eq!(east, vec!["1", ""]);
}

#[test]
fn column_selection_missing_is_null() {
    let path = temp_path("select");
    write_orders(&path);
    let spec = format!("parquet {} $customer $missing $qty", path.display());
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
fn multi_row_group_take_writes_one() {
    let path = temp_path("groups");
    write_batch(&path, orders_batch(), Some(1));
    let spec = format!("parquet {} | take 1 | spec $customer 1", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["Ann"]);
}

#[test]
fn decimals_integer_or_string() {
    let path = temp_path("dec");
    let values = Decimal128Array::from(vec![12000_i128, 1250, 99])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([("price", Arc::new(values) as ArrayRef)]).unwrap();
    write_batch(&path, batch, None);
    let spec = format!("parquet {}", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = out
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows[0]["price"], 120);
    assert_eq!(rows[1]["price"], Value::String("12.50".into()));
    assert_eq!(rows[2]["price"], Value::String("0.99".into()));
}

#[test]
fn timestamps_dates_and_times() {
    let path = temp_path("ts");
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
    write_batch(&path, batch, None);
    let spec = format!("parquet {}", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    let v: Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["when"], "2026-12-02T21:04:00Z");
    assert_eq!(v["when_ms"], "2026-12-02T21:04:00.123Z");
    assert_eq!(v["day"], "1970-01-01");
    assert_eq!(v["clock"], "07:04:05");
}

fn crate_unix(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> i64 {
    // Civil helper is crate-private; compute the Unix seconds here the same way.
    // 1970-01-01 is day 0.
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
fn nan_and_infinite_float_are_null_with_one_note() {
    let path = temp_path("nan");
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
    write_batch(&path, batch, None);
    let spec = format!("parquet {} | hole", path.display());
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
    let err = err_of("parquet /no/such/portable-pipelines-parquet.parquet | hole");
    assert!(
        err.contains("file read") || err.contains("No such") || err.contains("cannot find"),
        "{err}"
    );
}

#[test]
fn invalid_file_fails() {
    let path = temp_path("junk");
    std::fs::write(&path, b"not parquet").unwrap();
    let spec = format!("parquet {} | hole", path.display());
    let err = err_of(&spec);
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("file read"), "{err}");
}

#[test]
fn must_be_first() {
    let path = temp_path("first");
    write_orders(&path);
    let spec = format!("literal x | parquet {} | hole", path.display());
    let err = err_of(&spec);
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("must be a first stage"), "{err}");
}

#[test]
fn take_stops_after_one_from_builder() {
    let path = temp_path("take");
    write_batch(&path, orders_batch(), Some(1));
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage(
        "PARQUET",
        StageRegistry::default()
            .create("PARQUET", vec![path.display().to_string()])
            .expect("PARQUET"),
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

fn parquet_meta(path: &Path) -> (usize, Compression) {
    let file = File::open(path).unwrap();
    let builder =
        parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
    let meta = builder.metadata();
    let n = meta.num_row_groups();
    let codec = meta.row_group(0).columns()[0].compression();
    (n, codec)
}

fn parquet_field_type(path: &Path, name: &str) -> DataType {
    let file = File::open(path).unwrap();
    let builder =
        parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(file).unwrap();
    builder
        .schema()
        .field_with_name(name)
        .unwrap()
        .data_type()
        .clone()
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
        "PARQUET",
        StageRegistry::default()
            .create("PARQUET", args)
            .expect("PARQUET"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    b.run().map_err(|e| e.to_string())?;
    let copied = collected.borrow().clone();
    Ok(copied)
}

#[test]
fn write_each_compression_round_trips() {
    let rec = r#"{"customer":"Ann","qty":3}"#;
    for codec in ["SNAPPY", "ZSTD", "GZIP", "LZ4", "UNCOMPRESSED"] {
        let path = temp_path(&format!("w-{codec}"));
        run_write(&[rec], &path, &[codec]).unwrap();
        let out = run_spec_collect(&format!("parquet {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(out, vec![rec], "{codec}");
    }
}

#[test]
fn write_snappy_is_the_default_codec() {
    let path = temp_path("default-snappy");
    run_write(&[r#"{"n":1}"#], &path, &[]).unwrap();
    let (_groups, codec) = parquet_meta(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(codec, Compression::SNAPPY);
}

#[test]
fn write_nulls_missing_and_extra_fields() {
    let path = temp_path("nulls");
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
    let out = run_spec_collect(&format!("parquet {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = out
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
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
fn write_nested_object_and_array() {
    let path = temp_path("nested-w");
    run_write(
        &[r#"{"branch":"Harbor","books":[{"title":"Dune","copies":3}]}"#],
        &path,
        &[],
    )
    .unwrap();
    let titles = run_spec_collect(&format!(
        "parquet {} | spec $books.0.title 1",
        path.display()
    ));
    let copies = run_spec_collect(&format!(
        "parquet {} | spec $books.0.copies 1",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(titles, vec!["Dune"]);
    assert_eq!(copies, vec!["3"]);
}

#[test]
fn write_type_mismatch_names_field_record_and_types() {
    let path = temp_path("mismatch");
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
    let path = temp_path("int-then-float");
    run_write(&[r#"{"qty":1}"#, r#"{"qty":1.5}"#], &path, &[]).unwrap();
    assert_eq!(parquet_field_type(&path, "qty"), DataType::Float64);
    let out = run_spec_collect(&format!("parquet {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = out
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows[0]["qty"].as_f64(), Some(1.0));
    assert_eq!(rows[1]["qty"].as_f64(), Some(1.5));
}

#[test]
fn write_float_then_integer_writes_integers_as_floats() {
    let path = temp_path("float-then-int");
    run_write(&[r#"{"qty":1.5}"#, r#"{"qty":3}"#], &path, &[]).unwrap();
    assert_eq!(parquet_field_type(&path, "qty"), DataType::Float64);
    let out = run_spec_collect(&format!("parquet {}", path.display()));
    let _ = std::fs::remove_file(&path);
    let rows: Vec<Value> = out
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows[0]["qty"].as_f64(), Some(1.5));
    assert_eq!(rows[1]["qty"].as_f64(), Some(3.0));
}

#[test]
fn write_float_after_flushed_integer_suggests_decimals() {
    let path = temp_path("float-after-flush");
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
fn write_copies_through_like_gt() {
    let path = temp_path("copy");
    let copied = run_write(&[r#"{"customer":"Ann"}"#], &path, &[]).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(copied, vec![r#"{"customer":"Ann"}"#]);
}

#[test]
fn write_large_file_has_several_row_groups() {
    let path = temp_path("groups-w");
    let rows: Vec<String> = (0..2500).map(|i| format!(r#"{{"n":{i}}}"#)).collect();
    let refs: Vec<&str> = rows.iter().map(|s| s.as_str()).collect();
    run_write(&refs, &path, &[]).unwrap();
    let (groups, _) = parquet_meta(&path);
    let out = run_spec_collect(&format!("parquet {}", path.display()));
    let _ = std::fs::remove_file(&path);
    assert!(
        groups >= 2,
        "expected more than one row group, got {groups}"
    );
    assert_eq!(out.len(), 2500);
}

#[test]
fn csv_to_parquet_to_json_matches_orders_csv() {
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    let outp = temp_path("orders-round");
    let spec = format!(
        "< {} | csv | parquet write {} | hole",
        csv.display(),
        outp.display()
    );
    run_spec(&spec).unwrap();
    let from_parquet = run_spec_collect(&format!("parquet {}", outp.display()));
    let from_csv = run_spec_collect(&format!("< {} | csv", csv.display()));
    let _ = std::fs::remove_file(&outp);
    assert_eq!(from_parquet, from_csv);
    assert_eq!(from_parquet.len(), 3);
    let v: Value = serde_json::from_str(&from_parquet[0]).unwrap();
    assert_eq!(v["customer"], "Ann");
    assert_eq!(v["qty"], 3);
}

#[test]
fn write_must_not_be_first() {
    let path = temp_path("not-first");
    let err = err_of(&format!("parquet write {} | hole", path.display()));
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
        "literal hello | parquet write {} | hole",
        path.display()
    ));
    let _ = std::fs::remove_file(&path);
    assert!(err.contains("not a JSON object"), "{err}");
}

fn spark_orders_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/orders-spark")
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

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "portable-pipelines-parquet-dir-{label}-{}",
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

// Spark 4.3.0 wrote tests/fixtures/orders-spark from examples/orders.csv
// (scripts/gen-orders-spark.py: partitionBy region, one row per part file).
#[test]
fn spark_folder_matches_orders_csv_and_fills_region() {
    let dir = spark_orders_dir();
    assert!(
        dir.is_dir(),
        "tests/fixtures/orders-spark should be checked in"
    );
    assert!(dir.join("_SUCCESS").is_file());
    let csv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/orders.csv");
    let mut from_folder = json_rows(&run_spec_collect(&format!("parquet {}", dir.display())));
    let mut from_csv = json_rows(&run_spec_collect(&format!("< {} | csv", csv.display())));
    by_customer(&mut from_folder);
    by_customer(&mut from_csv);
    assert_eq!(from_folder.len(), 3);
    assert_eq!(from_folder, from_csv);
    assert_eq!(from_folder[0]["customer"], "Ann");
    assert_eq!(from_folder[0]["region"], "East");
    assert_eq!(from_folder[1]["customer"], "Ben");
    assert_eq!(from_folder[1]["region"], "West");
    assert_eq!(from_folder[2]["customer"], "Cam");
    assert_eq!(from_folder[2]["region"], "East");
}

#[test]
fn spark_folder_column_select_includes_partition() {
    let dir = spark_orders_dir();
    let out = run_spec_collect(&format!("parquet {} $customer $region", dir.display()));
    let mut rows = json_rows(&out);
    by_customer(&mut rows);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["region"], "East");
    assert!(rows[0].get("qty").is_none());
    assert_eq!(rows[1]["region"], "West");
}

#[test]
fn folder_skips_housekeeping_files() {
    let dir = temp_dir("housekeeping");
    write_batch(&dir.join("keep.parquet"), one_customer_batch("Ann"), None);
    std::fs::write(dir.join("_SUCCESS"), b"").unwrap();
    std::fs::write(dir.join("keep.parquet.crc"), b"not parquet").unwrap();
    let hidden = dir.join("_temporary");
    std::fs::create_dir(&hidden).unwrap();
    write_batch(
        &hidden.join("skip.parquet"),
        one_customer_batch("Zed"),
        None,
    );
    let dot = dir.join(".hidden.parquet");
    write_batch(&dot, one_customer_batch("Dot"), None);
    let out = run_spec_collect(&format!("parquet {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 1, "{out:?}");
    assert_eq!(rows[0]["customer"], "Ann");
}

#[test]
fn empty_folder_fails_clearly() {
    let dir = temp_dir("empty");
    std::fs::write(dir.join("_SUCCESS"), b"").unwrap();
    let err = err_of(&format!("parquet {} | hole", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(err.contains("no Parquet files"), "{err}");
}

#[test]
fn folder_mixed_schemas_keep_each_files_fields() {
    let dir = temp_dir("mixed");
    write_batch(
        &dir.join("a.parquet"),
        RecordBatch::try_from_iter([
            (
                "customer",
                Arc::new(StringArray::from(vec!["Ann"])) as ArrayRef,
            ),
            ("qty", Arc::new(Int64Array::from(vec![3])) as ArrayRef),
        ])
        .unwrap(),
        None,
    );
    write_batch(
        &dir.join("b.parquet"),
        RecordBatch::try_from_iter([
            (
                "customer",
                Arc::new(StringArray::from(vec!["Ben"])) as ArrayRef,
            ),
            ("amount", Arc::new(Int64Array::from(vec![80])) as ArrayRef),
        ])
        .unwrap(),
        None,
    );
    let out = run_spec_collect(&format!("parquet {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["qty"], 3);
    assert!(rows[0].get("amount").is_none());
    assert_eq!(rows[1]["customer"], "Ben");
    assert_eq!(rows[1]["amount"], 80);
    assert!(rows[1].get("qty").is_none());
}

#[test]
fn folder_file_column_wins_over_partition_path() {
    let dir = temp_dir("file-wins");
    let part = dir.join("region=West");
    std::fs::create_dir(&part).unwrap();
    write_batch(
        &part.join("rows.parquet"),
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
        None,
    );
    let out = run_spec_collect(&format!("parquet {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["region"], "East");
}

#[test]
fn folder_hive_default_partition_is_null() {
    let dir = temp_dir("hive-default");
    let part = dir.join("region=__HIVE_DEFAULT_PARTITION__");
    std::fs::create_dir(&part).unwrap();
    write_batch(&part.join("rows.parquet"), one_customer_batch("Ann"), None);
    let out = run_spec_collect(&format!("parquet {}", dir.display()));
    let _ = std::fs::remove_dir_all(&dir);
    let rows = json_rows(&out);
    assert_eq!(rows[0]["customer"], "Ann");
    assert_eq!(rows[0]["region"], Value::Null);
}
