//! PARQUET — portable stage. Reads or writes a Parquet file as JSON object records.
//!
//! Reader: `parquet <path> [$col ...]`. Must be first. The stage opens the
//! path itself, because `<` is line-oriented. A file is one Parquet file. A
//! folder is every `*.parquet` part file under it, recursively, in sorted
//! path order (Spark output folders, including `_SUCCESS` and `.crc`). Each
//! row is one compact JSON object. An optional `$column` list selects
//! columns; a selected column that is missing becomes null. Rows are
//! streamed one batch at a time.
//!
//! Writer: `parquet write <path> [SNAPPY|ZSTD|GZIP|LZ4|UNCOMPRESSED]`. Must
//! not be first. SNAPPY is the default. Copies records through when the
//! primary output is connected.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use arrow_array::cast::AsArray;
use arrow_array::types::{
    Decimal128Type, Decimal256Type, Decimal32Type, Decimal64Type, DurationMicrosecondType,
    DurationMillisecondType, DurationNanosecondType, DurationSecondType, Float16Type, Float32Type,
    Float64Type, Int16Type, Int32Type, Int64Type, Int8Type, Time32MillisecondType,
    Time32SecondType, Time64MicrosecondType, Time64NanosecondType, TimestampMicrosecondType,
    TimestampMillisecondType, TimestampNanosecondType, TimestampSecondType, UInt16Type, UInt32Type,
    UInt64Type, UInt8Type,
};
use arrow_array::{Array, RecordBatch};
use arrow_schema::{DataType, TimeUnit};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ProjectionMask;
use pipe_core::{Record, StageCtx, StreamId};
use serde_json::{Map, Number, Value};

use crate::civil::{civil_from_days, from_unix_seconds};
use crate::json_row::{
    csv_detect_number, parse_field_path, parse_json_field_ref, write_json_object, FieldSeg,
};

const NAN_NOTE: &str = "PARQUET: a NaN or infinite floating-point value was written as null";

#[derive(Clone, Debug)]
pub struct ParquetSpec {
    pub path: String,
    pub columns: Vec<String>,
}

pub enum ParquetOp {
    Read(ParquetSpec),
    Write(crate::parquet_write::ParquetWriteSpec),
}

pub fn parquet(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_parquet_op(&args) {
        Ok(ParquetOp::Read(spec)) => run_parquet(ctx, spec),
        Ok(ParquetOp::Write(spec)) => crate::parquet_write::run_parquet_write(ctx, spec),
        Err(e) => ctx.fail(format!("PARQUET: {e}")),
    })
}

pub fn check_parquet(args: &[String]) -> Result<(), String> {
    parse_parquet_op(args).map(|_| ())
}

pub fn parse_parquet_op(args: &[String]) -> Result<ParquetOp, String> {
    if args
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case("WRITE"))
    {
        crate::parquet_write::parse_write(&args[1..]).map(ParquetOp::Write)
    } else {
        parse_parquet(args).map(ParquetOp::Read)
    }
}

pub fn parse_parquet(args: &[String]) -> Result<ParquetSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("a path is required".into());
    }
    let path = args[0].clone();
    let mut columns = Vec::new();
    for tok in &args[1..] {
        let (segs, spelled) = column_token(tok)?;
        if segs.len() != 1 {
            return Err(format!("column {spelled} must be a top-level $field"));
        }
        match &segs[0] {
            FieldSeg::Key(k) => {
                if !columns.iter().any(|c| c == k) {
                    columns.push(k.clone());
                }
            }
            FieldSeg::Index(_) => {
                return Err(format!("column {spelled} must be a top-level $field"));
            }
        }
    }
    Ok(ParquetSpec { path, columns })
}

fn column_token(tok: &str) -> Result<(Vec<FieldSeg>, String), String> {
    if let Some(path) = parse_json_field_ref(tok) {
        return Ok((path, tok.to_string()));
    }
    if let Some(path) = parse_field_path(tok) {
        return Ok((path, format!("${tok}")));
    }
    Err(format!("not a field name: {tok}"))
}

fn run_parquet(ctx: &mut StageCtx, spec: ParquetSpec) {
    if ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("PARQUET must be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("PARQUET: only the primary input may be connected");
            return;
        }
    }
    if !ctx.output_connected(StreamId::PRIMARY) {
        return;
    }

    let meta = match fs::metadata(&spec.path) {
        Ok(m) => m,
        Err(e) => {
            ctx.fail(format!("file read {}: {e}", spec.path));
            return;
        }
    };
    ctx.select_output(StreamId::PRIMARY);
    if meta.is_dir() {
        let parts = match collect_part_files(Path::new(&spec.path)) {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e);
                return;
            }
        };
        if parts.is_empty() {
            ctx.fail(format!("file read {}: no Parquet files", spec.path));
            return;
        }
        for part in parts {
            if !ctx.output_connected(StreamId::PRIMARY) {
                return;
            }
            if !read_parquet_file(ctx, &part.path, &spec.columns, &part.partitions) {
                return;
            }
        }
    } else if !read_parquet_file(ctx, Path::new(&spec.path), &spec.columns, &[]) {
        return;
    }
}

struct PartFile {
    path: PathBuf,
    partitions: Vec<(String, Value)>,
}

fn skip_entry_name(name: &str) -> bool {
    name.starts_with('_') || name.starts_with('.') || name.ends_with(".crc")
}

fn is_parquet_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".parquet")
}

fn collect_part_files(root: &Path) -> Result<Vec<PartFile>, String> {
    let mut out = Vec::new();
    walk_parts(root, &mut Vec::new(), &mut out)?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

fn walk_parts(
    dir: &Path,
    stack: &mut Vec<(String, Value)>,
    out: &mut Vec<PartFile>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("file read {}: {e}", dir.display()))?;
    for ent in entries {
        let ent = ent.map_err(|e| format!("file read {}: {e}", dir.display()))?;
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if skip_entry_name(&name) {
            continue;
        }
        let path = ent.path();
        let ft = ent
            .file_type()
            .map_err(|e| format!("file read {}: {e}", path.display()))?;
        if ft.is_dir() {
            let pushed = hive_partition(&name);
            if let Some(p) = pushed.clone() {
                stack.push(p);
            }
            walk_parts(&path, stack, out)?;
            if pushed.is_some() {
                stack.pop();
            }
        } else if ft.is_file() && is_parquet_name(&name) {
            out.push(PartFile {
                path,
                partitions: stack.clone(),
            });
        }
    }
    Ok(())
}

fn hive_partition(name: &str) -> Option<(String, Value)> {
    let eq = name.find('=')?;
    if eq == 0 {
        return None;
    }
    let key = percent_decode(&name[..eq]);
    if key.is_empty() {
        return None;
    }
    let raw = percent_decode(&name[eq + 1..]);
    if raw == "__HIVE_DEFAULT_PARTITION__" {
        return Some((key, Value::Null));
    }
    Some((key, partition_json(&raw)))
}

fn partition_json(s: &str) -> Value {
    match csv_detect_number(s) {
        Some(n) if n.as_i64().is_some() || n.as_u64().is_some() => Value::Number(n),
        _ => Value::String(s.to_string()),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Returns false when the stage should stop (fail or downstream closed).
fn read_parquet_file(
    ctx: &mut StageCtx,
    path: &Path,
    columns: &[String],
    partitions: &[(String, Value)],
) -> bool {
    let path_s = path.display().to_string();
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            ctx.fail(format!("file read {path_s}: {e}"));
            return false;
        }
    };

    let builder = match ParquetRecordBatchReaderBuilder::try_new(file) {
        Ok(b) => b,
        Err(e) => {
            ctx.fail(file_read_err(&path_s, &e));
            return false;
        }
    };

    let arrow_schema = builder.schema().clone();
    let parquet_schema = builder.parquet_schema();
    let projection = if columns.is_empty() {
        ProjectionMask::all()
    } else {
        let mut root_idx = Vec::new();
        for name in columns {
            if let Some((i, _)) = arrow_schema.fields().find(name) {
                root_idx.push(i);
            }
        }
        if root_idx.is_empty() {
            ProjectionMask::none(parquet_schema.num_columns())
        } else {
            ProjectionMask::roots(parquet_schema, root_idx)
        }
    };

    let reader = match builder.with_projection(projection).build() {
        Ok(r) => r,
        Err(e) => {
            ctx.fail(file_read_err(&path_s, &e));
            return false;
        }
    };

    for batch in reader {
        let batch = match batch {
            Ok(b) => b,
            Err(e) => {
                ctx.fail(file_read_err(&path_s, &e));
                return false;
            }
        };
        for row in 0..batch.num_rows() {
            if !ctx.output_connected(StreamId::PRIMARY) {
                return false;
            }
            let value = match row_to_json(&batch, row, columns, partitions, ctx) {
                Ok(v) => v,
                Err(e) => {
                    ctx.fail(format!("PARQUET: {e}"));
                    return false;
                }
            };
            let text = match write_json_object(&value) {
                Ok(s) => s,
                Err(e) => {
                    ctx.fail(format!("PARQUET: {e}"));
                    return false;
                }
            };
            if ctx.write(Record::from(text)).is_err() {
                return false;
            }
        }
    }
    true
}

fn file_read_err(path: &str, err: &impl std::fmt::Display) -> String {
    format!("file read {path}: {err}")
}

fn row_to_json(
    batch: &RecordBatch,
    row: usize,
    selected: &[String],
    partitions: &[(String, Value)],
    ctx: &mut StageCtx,
) -> Result<Value, String> {
    let mut map = Map::new();
    if selected.is_empty() {
        for (field, col) in batch.schema().fields().iter().zip(batch.columns()) {
            map.insert(field.name().clone(), json_value(col.as_ref(), row, ctx)?);
        }
        for (name, value) in partitions {
            if !map.contains_key(name) {
                map.insert(name.clone(), value.clone());
            }
        }
    } else {
        for name in selected {
            let v = if let Some(col) = batch.column_by_name(name) {
                json_value(col.as_ref(), row, ctx)?
            } else if let Some((_, value)) = partitions.iter().find(|(k, _)| k == name) {
                value.clone()
            } else {
                Value::Null
            };
            map.insert(name.clone(), v);
        }
    }
    Ok(Value::Object(map))
}

fn json_value(array: &dyn Array, row: usize, ctx: &mut StageCtx) -> Result<Value, String> {
    if array.is_null(row) {
        return Ok(Value::Null);
    }
    match array.data_type() {
        DataType::Null => Ok(Value::Null),
        DataType::Boolean => Ok(Value::Bool(array.as_boolean().value(row))),
        DataType::Int8 => Ok(Value::from(
            array.as_primitive::<Int8Type>().value(row) as i64
        )),
        DataType::Int16 => Ok(Value::from(
            array.as_primitive::<Int16Type>().value(row) as i64
        )),
        DataType::Int32 => Ok(Value::from(
            array.as_primitive::<Int32Type>().value(row) as i64
        )),
        DataType::Int64 => Ok(Value::from(array.as_primitive::<Int64Type>().value(row))),
        DataType::UInt8 => Ok(Value::from(
            array.as_primitive::<UInt8Type>().value(row) as u64
        )),
        DataType::UInt16 => Ok(Value::from(
            array.as_primitive::<UInt16Type>().value(row) as u64
        )),
        DataType::UInt32 => Ok(Value::from(
            array.as_primitive::<UInt32Type>().value(row) as u64
        )),
        DataType::UInt64 => Ok(Value::from(array.as_primitive::<UInt64Type>().value(row))),
        DataType::Float16 => json_from_f64(
            array.as_primitive::<Float16Type>().value(row).to_f32() as f64,
            ctx,
        ),
        DataType::Float32 => {
            json_from_f64(array.as_primitive::<Float32Type>().value(row) as f64, ctx)
        }
        DataType::Float64 => json_from_f64(array.as_primitive::<Float64Type>().value(row), ctx),
        DataType::Decimal32(_, _) => Ok(json_from_decimal_string(
            &array.as_primitive::<Decimal32Type>().value_as_string(row),
        )),
        DataType::Decimal64(_, _) => Ok(json_from_decimal_string(
            &array.as_primitive::<Decimal64Type>().value_as_string(row),
        )),
        DataType::Decimal128(_, _) => Ok(json_from_decimal_string(
            &array.as_primitive::<Decimal128Type>().value_as_string(row),
        )),
        DataType::Decimal256(_, _) => Ok(json_from_decimal_string(
            &array.as_primitive::<Decimal256Type>().value_as_string(row),
        )),
        DataType::Date32 => {
            let days = array
                .as_primitive::<arrow_array::types::Date32Type>()
                .value(row) as i64;
            Ok(Value::String(format_iso_date(days)))
        }
        DataType::Date64 => {
            let ms = array
                .as_primitive::<arrow_array::types::Date64Type>()
                .value(row);
            let days = ms.div_euclid(86_400_000);
            Ok(Value::String(format_iso_date(days)))
        }
        DataType::Time32(TimeUnit::Second) => {
            let s = array.as_primitive::<Time32SecondType>().value(row) as i64;
            Ok(Value::String(format_hms(s)))
        }
        DataType::Time32(TimeUnit::Millisecond) => {
            let ms = array.as_primitive::<Time32MillisecondType>().value(row) as i64;
            Ok(Value::String(format_hms(ms.div_euclid(1000))))
        }
        DataType::Time64(TimeUnit::Microsecond) => {
            let us = array.as_primitive::<Time64MicrosecondType>().value(row);
            Ok(Value::String(format_hms(us.div_euclid(1_000_000))))
        }
        DataType::Time64(TimeUnit::Nanosecond) => {
            let ns = array.as_primitive::<Time64NanosecondType>().value(row);
            Ok(Value::String(format_hms(ns.div_euclid(1_000_000_000))))
        }
        DataType::Timestamp(unit, _) => json_timestamp(array, row, *unit),
        DataType::Duration(TimeUnit::Second) => Ok(Value::from(
            array.as_primitive::<DurationSecondType>().value(row),
        )),
        DataType::Duration(TimeUnit::Millisecond) => Ok(Value::from(
            array.as_primitive::<DurationMillisecondType>().value(row),
        )),
        DataType::Duration(TimeUnit::Microsecond) => Ok(Value::from(
            array.as_primitive::<DurationMicrosecondType>().value(row),
        )),
        DataType::Duration(TimeUnit::Nanosecond) => Ok(Value::from(
            array.as_primitive::<DurationNanosecondType>().value(row),
        )),
        DataType::Utf8 => Ok(Value::String(
            array.as_string::<i32>().value(row).to_string(),
        )),
        DataType::LargeUtf8 => Ok(Value::String(
            array.as_string::<i64>().value(row).to_string(),
        )),
        DataType::Utf8View => Ok(Value::String(array.as_string_view().value(row).to_string())),
        DataType::Binary => Ok(Value::String(encode_base64(
            array.as_binary::<i32>().value(row),
        ))),
        DataType::LargeBinary => Ok(Value::String(encode_base64(
            array.as_binary::<i64>().value(row),
        ))),
        DataType::BinaryView => Ok(Value::String(encode_base64(
            array.as_binary_view().value(row),
        ))),
        DataType::FixedSizeBinary(_) => {
            let a = array
                .as_any()
                .downcast_ref::<arrow_array::FixedSizeBinaryArray>()
                .expect("fixed-size binary");
            Ok(Value::String(encode_base64(a.value(row))))
        }
        DataType::List(_) => json_list(array.as_list::<i32>().value(row).as_ref(), ctx),
        DataType::LargeList(_) => json_list(array.as_list::<i64>().value(row).as_ref(), ctx),
        DataType::FixedSizeList(_, _) => {
            json_list(array.as_fixed_size_list().value(row).as_ref(), ctx)
        }
        DataType::Struct(_) => json_struct(array.as_struct(), row, ctx),
        DataType::Map(_, _) => json_map(array.as_map(), row, ctx),
        DataType::Dictionary(key, _) => json_dictionary(array, row, key.as_ref(), ctx),
        other => Err(format!("unsupported Parquet column type {other}")),
    }
}

fn json_from_f64(n: f64, ctx: &mut StageCtx) -> Result<Value, String> {
    match Number::from_f64(n) {
        Some(num) => Ok(Value::Number(num)),
        None => {
            ctx.note(NAN_NOTE);
            Ok(Value::Null)
        }
    }
}

/// A decimal is a JSON integer when it is a whole value that fits i64.
/// Otherwise it stays a string, so nothing is rounded away.
fn json_from_decimal_string(s: &str) -> Value {
    match whole_i64_decimal(s) {
        Some(n) => Value::from(n),
        None => Value::String(s.to_string()),
    }
}

fn whole_i64_decimal(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let (neg, rest) = if let Some(r) = t.strip_prefix('-') {
        (true, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (false, r)
    } else {
        (false, t)
    };
    if rest.is_empty() {
        return None;
    }
    let (int_part, frac) = match rest.split_once('.') {
        Some((i, f)) => {
            if f.chars().any(|c| c != '0') {
                return None;
            }
            (i, true)
        }
        None => (rest, false),
    };
    let _ = frac;
    if int_part.is_empty() || !int_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i64 = int_part.parse().ok()?;
    if neg {
        n.checked_neg()
    } else {
        Some(n)
    }
}

fn format_iso_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    if (0..=9999).contains(&year) {
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        format!("{year}-{month:02}-{day:02}")
    }
}

fn format_hms(seconds_from_midnight: i64) -> String {
    let s = seconds_from_midnight.rem_euclid(86_400) as u32;
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

fn json_timestamp(array: &dyn Array, row: usize, unit: TimeUnit) -> Result<Value, String> {
    let n = match unit {
        TimeUnit::Second => array.as_primitive::<TimestampSecondType>().value(row),
        TimeUnit::Millisecond => array.as_primitive::<TimestampMillisecondType>().value(row),
        TimeUnit::Microsecond => array.as_primitive::<TimestampMicrosecondType>().value(row),
        TimeUnit::Nanosecond => array.as_primitive::<TimestampNanosecondType>().value(row),
    };
    let (secs, nanos) = split_timestamp(n, unit);
    Ok(Value::String(format_iso_timestamp(secs, nanos)?))
}

fn split_timestamp(n: i64, unit: TimeUnit) -> (i64, u32) {
    match unit {
        TimeUnit::Second => (n, 0),
        TimeUnit::Millisecond => (
            n.div_euclid(1_000),
            (n.rem_euclid(1_000) * 1_000_000) as u32,
        ),
        TimeUnit::Microsecond => (
            n.div_euclid(1_000_000),
            (n.rem_euclid(1_000_000) * 1_000) as u32,
        ),
        TimeUnit::Nanosecond => (
            n.div_euclid(1_000_000_000),
            n.rem_euclid(1_000_000_000) as u32,
        ),
    }
}

fn format_iso_timestamp(seconds: i64, subsec_nanos: u32) -> Result<String, String> {
    let dt = from_unix_seconds(seconds)?;
    let year = if (0..=9999).contains(&dt.year) {
        format!("{:04}", dt.year)
    } else {
        dt.year.to_string()
    };
    if subsec_nanos == 0 {
        return Ok(format!(
            "{year}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            dt.month, dt.day, dt.hour, dt.minute, dt.second
        ));
    }
    let mut frac = format!("{subsec_nanos:09}");
    while frac.ends_with('0') {
        frac.pop();
    }
    Ok(format!(
        "{year}-{:02}-{:02}T{:02}:{:02}:{:02}.{frac}Z",
        dt.month, dt.day, dt.hour, dt.minute, dt.second
    ))
}

fn json_list(values: &dyn Array, ctx: &mut StageCtx) -> Result<Value, String> {
    let mut out = Vec::with_capacity(values.len());
    for i in 0..values.len() {
        out.push(json_value(values, i, ctx)?);
    }
    Ok(Value::Array(out))
}

fn json_struct(
    array: &arrow_array::StructArray,
    row: usize,
    ctx: &mut StageCtx,
) -> Result<Value, String> {
    let mut map = Map::new();
    for (field, col) in array.fields().iter().zip(array.columns()) {
        map.insert(field.name().clone(), json_value(col.as_ref(), row, ctx)?);
    }
    Ok(Value::Object(map))
}

fn json_map(
    array: &arrow_array::MapArray,
    row: usize,
    ctx: &mut StageCtx,
) -> Result<Value, String> {
    let entries = array.value(row);
    let keys = entries.column(0);
    let vals = entries.column(1);
    let mut map = Map::new();
    for i in 0..entries.len() {
        let key = match json_value(keys.as_ref(), i, ctx)? {
            Value::String(s) => s,
            other => match other {
                Value::Null => "null".to_string(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                v => serde_json::to_string(&v).unwrap_or_default(),
            },
        };
        map.insert(key, json_value(vals.as_ref(), i, ctx)?);
    }
    Ok(Value::Object(map))
}

fn json_dictionary(
    array: &dyn Array,
    row: usize,
    key: &DataType,
    ctx: &mut StageCtx,
) -> Result<Value, String> {
    match key {
        DataType::Int8 => dict_at::<Int8Type>(array, row, ctx),
        DataType::Int16 => dict_at::<Int16Type>(array, row, ctx),
        DataType::Int32 => dict_at::<Int32Type>(array, row, ctx),
        DataType::Int64 => dict_at::<Int64Type>(array, row, ctx),
        DataType::UInt8 => dict_at::<UInt8Type>(array, row, ctx),
        DataType::UInt16 => dict_at::<UInt16Type>(array, row, ctx),
        DataType::UInt32 => dict_at::<UInt32Type>(array, row, ctx),
        DataType::UInt64 => dict_at::<UInt64Type>(array, row, ctx),
        other => Err(format!("unsupported Parquet dictionary key type {other}")),
    }
}

fn dict_at<K: arrow_array::types::ArrowDictionaryKeyType>(
    array: &dyn Array,
    row: usize,
    ctx: &mut StageCtx,
) -> Result<Value, String> {
    let dict = array.as_dictionary::<K>();
    let Some(idx) = dict.key(row) else {
        return Ok(Value::Null);
    };
    json_value(dict.values().as_ref(), idx, ctx)
}

fn encode_base64(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = u32::from(input[i]) << 16 | u32::from(input[i + 1]) << 8 | u32::from(input[i + 2]);
        out.push(ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push(ALPHABET[(n & 0x3f) as usize] as char);
        i += 3;
    }
    match input.len() - i {
        1 => {
            let n = u32::from(input[i]) << 16;
            out.push(ALPHABET[((n >> 18) & 0x3f) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 0x3f) as usize] as char);
            out.push('=');
            out.push('=');
        }
        2 => {
            let n = u32::from(input[i]) << 16 | u32::from(input[i + 1]) << 8;
            out.push(ALPHABET[((n >> 18) & 0x3f) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 0x3f) as usize] as char);
            out.push(ALPHABET[((n >> 6) & 0x3f) as usize] as char);
            out.push('=');
        }
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::civil::{to_unix_seconds, CivilDateTime};

    #[test]
    fn parse_path_and_columns() {
        let spec =
            parse_parquet(&["orders.parquet".into(), "$customer".into(), "$qty".into()]).unwrap();
        assert_eq!(spec.path, "orders.parquet");
        assert_eq!(spec.columns, vec!["customer", "qty"]);
        let spec = parse_parquet(&["orders.parquet".into(), "region".into()]).unwrap();
        assert_eq!(spec.columns, vec!["region"]);
        assert!(parse_parquet(&[]).unwrap_err().contains("path is required"));
        assert!(
            parse_parquet(&["f.parquet".into(), "$books.0.title".into()])
                .unwrap_err()
                .contains("top-level")
        );
        assert!(parse_parquet(&["f.parquet".into(), "123".into()])
            .unwrap_err()
            .contains("not a field name"));
        match parse_parquet_op(&["write".into(), "out.parquet".into()]).unwrap() {
            ParquetOp::Write(w) => assert_eq!(w.path, "out.parquet"),
            ParquetOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
    }

    #[test]
    fn skip_spark_housekeeping_names() {
        assert!(skip_entry_name("_SUCCESS"));
        assert!(skip_entry_name("._SUCCESS.crc"));
        assert!(skip_entry_name("_temporary"));
        assert!(skip_entry_name("_delta_log"));
        assert!(skip_entry_name(".hidden"));
        assert!(skip_entry_name("part-00000.parquet.crc"));
        assert!(!skip_entry_name("part-00000.snappy.parquet"));
        assert!(is_parquet_name("part-00000.snappy.parquet"));
        assert!(is_parquet_name("rows.PARQUET"));
        assert!(!is_parquet_name("_SUCCESS"));
    }

    #[test]
    fn hive_partition_integer_string_and_null() {
        assert_eq!(
            hive_partition("region=East"),
            Some(("region".into(), Value::String("East".into())))
        );
        assert_eq!(
            hive_partition("year=2024"),
            Some(("year".into(), Value::from(2024)))
        );
        assert_eq!(
            hive_partition("qty=__HIVE_DEFAULT_PARTITION__"),
            Some(("qty".into(), Value::Null))
        );
        assert_eq!(
            hive_partition("label=007"),
            Some(("label".into(), Value::String("007".into())))
        );
        assert_eq!(
            hive_partition("city=New%20York"),
            Some(("city".into(), Value::String("New York".into())))
        );
        assert!(hive_partition("plain").is_none());
    }

    #[test]
    fn decimal_whole_value_rule() {
        assert_eq!(json_from_decimal_string("120"), Value::from(120));
        assert_eq!(json_from_decimal_string("120.00"), Value::from(120));
        assert_eq!(json_from_decimal_string("-3.0"), Value::from(-3));
        assert_eq!(
            json_from_decimal_string("12.50"),
            Value::String("12.50".into())
        );
        assert_eq!(
            json_from_decimal_string("9223372036854775808"),
            Value::String("9223372036854775808".into())
        );
    }

    #[test]
    fn timestamp_keeps_fraction_when_present() {
        let secs = to_unix_seconds(CivilDateTime::new(2026, 12, 2, 21, 4, 0).unwrap());
        let s = format_iso_timestamp(secs, 0).unwrap();
        assert_eq!(s, "2026-12-02T21:04:00Z");
        let s = format_iso_timestamp(secs, 123_000_000).unwrap();
        assert_eq!(s, "2026-12-02T21:04:00.123Z");
        let s = format_iso_timestamp(secs, 1).unwrap();
        assert_eq!(s, "2026-12-02T21:04:00.000000001Z");
    }

    #[test]
    fn date_and_time_format() {
        assert_eq!(format_iso_date(0), "1970-01-01");
        assert_eq!(format_hms(7 * 3600 + 4 * 60 + 5), "07:04:05");
    }

    #[test]
    fn base64_padding() {
        assert_eq!(encode_base64(b"Man"), "TWFu");
        assert_eq!(encode_base64(b"a"), "YQ==");
        assert_eq!(encode_base64(b"ab"), "YWI=");
    }
}
