//! PARQUET WRITE — JSON object records become a Parquet file.
//!
//! Syntax: `parquet write <path> [SNAPPY|ZSTD|GZIP|LZ4|UNCOMPRESSED]`.
//! SNAPPY is the default. Must not be first. Copies each record through when
//! the primary output is connected, like `>`. The schema is inferred from the
//! first non-null value of each field; a field that stays null is optional
//! UTF-8. Extra keys are ignored. Integer and float in one field become
//! float before the first row group is written. Other type mismatches fail
//! the stage.

use std::fs::File;
use std::sync::Arc;

use arrow_array::builder::{
    make_builder, ArrayBuilder, BooleanBuilder, Float64Builder, Int64Builder, ListBuilder,
    StringBuilder, StructBuilder,
};
use arrow_array::RecordBatch;
use arrow_schema::{DataType, Field, Schema, SchemaRef};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, GzipLevel, ZstdLevel};
use parquet::file::properties::WriterProperties;
use pipe_core::{StageCtx, StreamId};
use serde_json::Value;

use crate::json_row::ensure_json_object;

/// Rows per Parquet row group. Keeps the in-memory batch bounded after the
/// schema has settled.
pub(crate) const ROW_GROUP_ROWS: usize = 1024;

#[derive(Clone, Debug)]
pub struct ParquetWriteSpec {
    pub path: String,
    pub compression: Compression,
}

pub fn parse_write(args: &[String]) -> Result<ParquetWriteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("WRITE needs a path".into());
    }
    let path = args[0].clone();
    let compression = match args.get(1).map(|s| s.as_str()) {
        None => Compression::SNAPPY,
        Some(tok) => parse_compression(tok)?,
    };
    if args.len() > 2 {
        return Err(format!("unrecognized operand {}", args[2]));
    }
    Ok(ParquetWriteSpec { path, compression })
}

fn parse_compression(tok: &str) -> Result<Compression, String> {
    match tok.to_ascii_uppercase().as_str() {
        "SNAPPY" => Ok(Compression::SNAPPY),
        "ZSTD" => Ok(Compression::ZSTD(ZstdLevel::default())),
        "GZIP" => Ok(Compression::GZIP(GzipLevel::default())),
        // LZ4_RAW is the current Parquet LZ4 codec; the older Hadoop LZ4 is
        // deprecated in parquet 59.3.
        "LZ4" => Ok(Compression::LZ4_RAW),
        "UNCOMPRESSED" => Ok(Compression::UNCOMPRESSED),
        _ => Err(format!(
            "unrecognized compression {tok} (SNAPPY, ZSTD, GZIP, LZ4, or UNCOMPRESSED)"
        )),
    }
}

pub fn run_parquet_write(ctx: &mut StageCtx, spec: ParquetWriteSpec) {
    if !ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("PARQUET WRITE must not be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("PARQUET WRITE: only the primary input may be connected");
            return;
        }
    }
    for stream in ctx.connected_outputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("PARQUET WRITE has no secondary output");
            return;
        }
    }

    let copy = ctx.output_connected(StreamId::PRIMARY);
    if copy {
        ctx.select_output(StreamId::PRIMARY);
    }

    let mut fields: Vec<InferredField> = Vec::new();
    let mut pending: Vec<(u64, Value)> = Vec::new();
    let mut recno: u64 = 0;
    let mut writer: Option<ArrowWriter<File>> = None;
    let mut schema: Option<SchemaRef> = None;
    // Int vs float can still promote while rows are only in `pending`.
    // After the first flush the Arrow schema is fixed.
    let mut schema_locked = false;

    while let Ok(Some(mut rec)) = ctx.read() {
        recno += 1;
        let value = match ensure_json_object(&mut rec) {
            Ok(v) => v,
            Err(e) => {
                ctx.fail(format!("PARQUET WRITE: {e}"));
                return;
            }
        };
        if copy && ctx.write(rec).is_err() {
            return;
        }
        if fields.is_empty() {
            let map = value.as_object().unwrap();
            fields = map
                .keys()
                .map(|k| InferredField {
                    name: k.clone(),
                    ty: None,
                })
                .collect();
        }
        if let Err(e) = absorb_row(&mut fields, value.as_ref(), recno, schema_locked) {
            ctx.fail(format!("PARQUET WRITE: {e}"));
            return;
        }
        pending.push((recno, value.as_ref().clone()));
        if !schema_locked && fields_complete(&fields) && pending.len() >= ROW_GROUP_ROWS {
            match start_writer(&spec, &mut fields) {
                Ok((s, w)) => {
                    schema = Some(s);
                    writer = Some(w);
                }
                Err(e) => {
                    ctx.fail(e);
                    return;
                }
            }
            schema_locked = true;
        }
        if let (Some(sch), Some(w)) = (schema.as_ref(), writer.as_mut()) {
            if pending.len() >= ROW_GROUP_ROWS {
                if let Err(e) = flush_pending(w, sch, &mut pending, &spec.path) {
                    ctx.fail(e);
                    return;
                }
            }
        }
    }

    if recno == 0 {
        match write_empty(&spec) {
            Ok(()) => {}
            Err(e) => ctx.fail(e),
        }
        return;
    }

    if schema.is_none() {
        fill_unknown_utf8(&mut fields);
        match start_writer(&spec, &mut fields) {
            Ok((s, w)) => {
                schema = Some(s);
                writer = Some(w);
            }
            Err(e) => {
                ctx.fail(e);
                return;
            }
        }
    }
    let sch = schema.as_ref().unwrap();
    let mut w = writer.take().unwrap();
    if let Err(e) = flush_pending(&mut w, sch, &mut pending, &spec.path) {
        ctx.fail(e);
        return;
    }
    if let Err(e) = w.close() {
        ctx.fail(format!("file write {}: {e}", spec.path));
    }
}

fn start_writer(
    spec: &ParquetWriteSpec,
    fields: &mut [InferredField],
) -> Result<(SchemaRef, ArrowWriter<File>), String> {
    fill_unknown_utf8(fields);
    let schema = Arc::new(schema_from_fields(fields));
    let file = File::create(&spec.path).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let props = WriterProperties::builder()
        .set_compression(spec.compression)
        .set_max_row_group_row_count(Some(ROW_GROUP_ROWS))
        .build();
    let writer = ArrowWriter::try_new(file, Arc::clone(&schema), Some(props))
        .map_err(|e| format!("file write {}: {e}", spec.path))?;
    Ok((schema, writer))
}

fn write_empty(spec: &ParquetWriteSpec) -> Result<(), String> {
    let schema = Arc::new(Schema::empty());
    let file = File::create(&spec.path).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let props = WriterProperties::builder()
        .set_compression(spec.compression)
        .set_max_row_group_row_count(Some(ROW_GROUP_ROWS))
        .build();
    let writer = ArrowWriter::try_new(file, schema, Some(props))
        .map_err(|e| format!("file write {}: {e}", spec.path))?;
    writer
        .close()
        .map_err(|e| format!("file write {}: {e}", spec.path))?;
    Ok(())
}

fn flush_pending(
    writer: &mut ArrowWriter<File>,
    schema: &SchemaRef,
    pending: &mut Vec<(u64, Value)>,
    path: &str,
) -> Result<(), String> {
    if pending.is_empty() {
        return Ok(());
    }
    let batch = rows_to_batch(schema, pending)?;
    writer
        .write(&batch)
        .map_err(|e| format!("file write {path}: {e}"))?;
    pending.clear();
    Ok(())
}

fn rows_to_batch(schema: &SchemaRef, rows: &[(u64, Value)]) -> Result<RecordBatch, String> {
    let mut builders: Vec<Box<dyn ArrayBuilder>> = schema
        .fields()
        .iter()
        .map(|f| make_builder(f.data_type(), rows.len()))
        .collect();
    for (recno, row) in rows {
        let map = row.as_object().unwrap();
        for (i, field) in schema.fields().iter().enumerate() {
            let path = format!("${}", field.name());
            append_json(
                builders[i].as_mut(),
                field.data_type(),
                map.get(field.name()),
                *recno,
                &path,
            )?;
        }
    }
    let arrays = builders.iter_mut().map(|b| b.finish()).collect();
    RecordBatch::try_new(Arc::clone(schema), arrays).map_err(|e| e.to_string())
}

fn append_json(
    builder: &mut dyn ArrayBuilder,
    ty: &DataType,
    value: Option<&Value>,
    recno: u64,
    path: &str,
) -> Result<(), String> {
    let value = match value {
        None | Some(Value::Null) => None,
        Some(v) => Some(v),
    };
    match ty {
        DataType::Boolean => {
            let b = downcast::<BooleanBuilder>(builder, "boolean")?;
            match value {
                None => b.append_null(),
                Some(Value::Bool(v)) => b.append_value(*v),
                Some(other) => return Err(mismatch(path, recno, other, "boolean")),
            }
        }
        DataType::Int64 => {
            let b = downcast::<Int64Builder>(builder, "integer")?;
            match value {
                None => b.append_null(),
                Some(Value::Number(n)) if n.as_i64().is_some() => {
                    b.append_value(n.as_i64().unwrap());
                }
                Some(other) if json_kind(other) == "float" => {
                    return Err(float_after_int_flush(path, recno));
                }
                Some(other) => return Err(mismatch(path, recno, other, "integer")),
            }
        }
        DataType::Float64 => {
            let b = downcast::<Float64Builder>(builder, "float")?;
            match value {
                None => b.append_null(),
                Some(Value::Number(n)) => {
                    let f = n
                        .as_f64()
                        .ok_or_else(|| mismatch(path, recno, &Value::Number(n.clone()), "float"))?;
                    b.append_value(f);
                }
                Some(other) => return Err(mismatch(path, recno, other, "float")),
            }
        }
        DataType::Utf8 => {
            let b = downcast::<StringBuilder>(builder, "string")?;
            match value {
                None => b.append_null(),
                Some(Value::String(s)) => b.append_value(s),
                Some(other) => return Err(mismatch(path, recno, other, "string")),
            }
        }
        DataType::List(item_field) => {
            let b = downcast::<ListBuilder<Box<dyn ArrayBuilder>>>(builder, "array")?;
            match value {
                None => {
                    b.append_null();
                }
                Some(Value::Array(items)) => {
                    for (i, item) in items.iter().enumerate() {
                        let child_path = format!("{path}.{i}");
                        let cell = if item.is_null() { None } else { Some(item) };
                        append_json(
                            b.values().as_mut(),
                            item_field.data_type(),
                            cell,
                            recno,
                            &child_path,
                        )?;
                    }
                    b.append(true);
                }
                Some(other) => return Err(mismatch(path, recno, other, "array")),
            }
        }
        DataType::Struct(fields) => {
            let b = downcast::<StructBuilder>(builder, "object")?;
            let child_meta: Vec<(String, DataType)> = fields
                .iter()
                .map(|f| (f.name().clone(), f.data_type().clone()))
                .collect();
            match value {
                None => {
                    for (i, (name, child_ty)) in child_meta.iter().enumerate() {
                        let child_path = format!("{path}.{name}");
                        append_json(
                            b.field_builders_mut()[i].as_mut(),
                            child_ty,
                            None,
                            recno,
                            &child_path,
                        )?;
                    }
                    b.append(false);
                }
                Some(Value::Object(map)) => {
                    for (i, (name, child_ty)) in child_meta.iter().enumerate() {
                        let child_path = format!("{path}.{name}");
                        append_json(
                            b.field_builders_mut()[i].as_mut(),
                            child_ty,
                            map.get(name),
                            recno,
                            &child_path,
                        )?;
                    }
                    b.append(true);
                }
                Some(other) => return Err(mismatch(path, recno, other, "object")),
            }
        }
        other => {
            return Err(format!(
                "internal: unsupported Arrow type {other:?} at {path}"
            ));
        }
    }
    Ok(())
}

fn downcast<'a, T: ArrayBuilder + 'static>(
    builder: &'a mut dyn ArrayBuilder,
    kind: &str,
) -> Result<&'a mut T, String> {
    builder
        .as_any_mut()
        .downcast_mut::<T>()
        .ok_or_else(|| format!("internal: builder is not {kind}"))
}

fn mismatch(path: &str, recno: u64, value: &Value, expected: &str) -> String {
    format!(
        "field {path} on record {recno} is a {}; expected {expected}",
        json_kind(value)
    )
}

fn float_after_int_flush(path: &str, recno: u64) -> String {
    format!(
        "field {path} on record {recno} is a float; expected integer. Write the first values as decimals if this column should be float."
    )
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.as_i64().is_some() => "integer",
        Value::Number(_) => "float",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[derive(Clone, Debug)]
struct InferredField {
    name: String,
    ty: Option<Inferred>,
}

#[derive(Clone, Debug)]
enum Inferred {
    Bool,
    Int,
    Float,
    Utf8,
    List(Box<Option<Inferred>>),
    Struct(Vec<InferredField>),
}

impl Inferred {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Bool => "boolean",
            Self::Int => "integer",
            Self::Float => "float",
            Self::Utf8 => "string",
            Self::List(_) => "array",
            Self::Struct(_) => "object",
        }
    }
}

fn infer_value(value: &Value) -> Inferred {
    match value {
        Value::Bool(_) => Inferred::Bool,
        Value::Number(n) if n.as_i64().is_some() => Inferred::Int,
        Value::Number(_) => Inferred::Float,
        Value::String(_) => Inferred::Utf8,
        Value::Array(items) => {
            let mut inner: Option<Inferred> = None;
            for item in items {
                if item.is_null() {
                    continue;
                }
                if inner.is_none() {
                    inner = Some(infer_value(item));
                }
            }
            Inferred::List(Box::new(inner))
        }
        Value::Object(map) => {
            let fields = map
                .iter()
                .map(|(k, v)| InferredField {
                    name: k.clone(),
                    ty: if v.is_null() {
                        None
                    } else {
                        Some(infer_value(v))
                    },
                })
                .collect();
            Inferred::Struct(fields)
        }
        Value::Null => Inferred::Utf8,
    }
}

fn absorb_row(
    fields: &mut [InferredField],
    row: &Value,
    recno: u64,
    locked: bool,
) -> Result<(), String> {
    let map = row.as_object().unwrap();
    for field in fields.iter_mut() {
        let path = format!("${}", field.name);
        if let Some(v) = map.get(&field.name) {
            absorb_slot(&mut field.ty, v, recno, &path, locked)?;
        }
    }
    Ok(())
}

fn absorb_slot(
    slot: &mut Option<Inferred>,
    value: &Value,
    recno: u64,
    path: &str,
    locked: bool,
) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    match slot {
        None => {
            *slot = Some(infer_value(value));
            if let Some(inferred) = slot.as_mut() {
                refine(inferred, value, recno, path, locked)?;
            }
            Ok(())
        }
        Some(inferred) => refine(inferred, value, recno, path, locked),
    }
}

fn refine(
    inferred: &mut Inferred,
    value: &Value,
    recno: u64,
    path: &str,
    locked: bool,
) -> Result<(), String> {
    if let Value::Number(n) = value {
        match inferred {
            Inferred::Int => {
                if n.as_i64().is_some() {
                    return Ok(());
                }
                if locked {
                    return Err(float_after_int_flush(path, recno));
                }
                *inferred = Inferred::Float;
                return Ok(());
            }
            Inferred::Float => return Ok(()),
            _ => {}
        }
    }
    match (inferred, value) {
        (Inferred::Bool, Value::Bool(_)) => Ok(()),
        (Inferred::Utf8, Value::String(_)) => Ok(()),
        (Inferred::List(inner), Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                let child = format!("{path}.{i}");
                absorb_slot(inner.as_mut(), item, recno, &child, locked)?;
            }
            Ok(())
        }
        (Inferred::Struct(fields), Value::Object(map)) => {
            for field in fields.iter_mut() {
                let child = format!("{path}.{}", field.name);
                if let Some(v) = map.get(&field.name) {
                    absorb_slot(&mut field.ty, v, recno, &child, locked)?;
                }
            }
            Ok(())
        }
        (inferred, other) => Err(format!(
            "field {path} on record {recno} is a {}; expected {}",
            json_kind(other),
            inferred.type_name()
        )),
    }
}

fn fields_complete(fields: &[InferredField]) -> bool {
    fields.iter().all(|f| slot_complete(&f.ty))
}

fn slot_complete(slot: &Option<Inferred>) -> bool {
    match slot {
        None => false,
        Some(Inferred::Bool | Inferred::Int | Inferred::Float | Inferred::Utf8) => true,
        Some(Inferred::List(inner)) => slot_complete(inner),
        Some(Inferred::Struct(fields)) => fields_complete(fields),
    }
}

fn fill_unknown_utf8(fields: &mut [InferredField]) {
    for f in fields {
        fill_slot_utf8(&mut f.ty);
    }
}

fn fill_slot_utf8(slot: &mut Option<Inferred>) {
    match slot {
        None => *slot = Some(Inferred::Utf8),
        Some(Inferred::List(inner)) => fill_slot_utf8(inner),
        Some(Inferred::Struct(fields)) => fill_unknown_utf8(fields),
        Some(_) => {}
    }
}

fn schema_from_fields(fields: &[InferredField]) -> Schema {
    Schema::new(
        fields
            .iter()
            .map(|f| Field::new(&f.name, inferred_data_type(f.ty.as_ref().unwrap()), true))
            .collect::<Vec<_>>(),
    )
}

fn inferred_data_type(ty: &Inferred) -> DataType {
    match ty {
        Inferred::Bool => DataType::Boolean,
        Inferred::Int => DataType::Int64,
        Inferred::Float => DataType::Float64,
        Inferred::Utf8 => DataType::Utf8,
        Inferred::List(inner) => {
            let item = inner
                .as_ref()
                .as_ref()
                .map(inferred_data_type)
                .unwrap_or(DataType::Utf8);
            DataType::List(Arc::new(Field::new_list_field(item, true)))
        }
        Inferred::Struct(fields) => {
            let children: Vec<Field> = fields
                .iter()
                .map(|f| Field::new(&f.name, inferred_data_type(f.ty.as_ref().unwrap()), true))
                .collect();
            DataType::Struct(children.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_write_defaults_to_snappy() {
        let spec = parse_write(&["out.parquet".into()]).unwrap();
        assert_eq!(spec.path, "out.parquet");
        assert_eq!(spec.compression, Compression::SNAPPY);
        let spec = parse_write(&["out.parquet".into(), "gzip".into()]).unwrap();
        assert!(matches!(spec.compression, Compression::GZIP(_)));
        let spec = parse_write(&["out.parquet".into(), "LZ4".into()]).unwrap();
        assert_eq!(spec.compression, Compression::LZ4_RAW);
        assert!(parse_write(&[]).unwrap_err().contains("path"));
        assert!(parse_write(&["out.parquet".into(), "BROTLI".into()])
            .unwrap_err()
            .contains("compression"));
        assert!(
            parse_write(&["out.parquet".into(), "SNAPPY".into(), "extra".into()])
                .unwrap_err()
                .contains("unrecognized")
        );
    }

    #[test]
    fn infer_integer_vs_float_promotes_until_locked() {
        let mut slot = None;
        absorb_slot(&mut slot, &Value::from(3), 1, "$qty", false).unwrap();
        assert!(matches!(slot, Some(Inferred::Int)));
        absorb_slot(&mut slot, &serde_json::json!(1.5), 2, "$qty", false).unwrap();
        assert!(matches!(slot, Some(Inferred::Float)));
        absorb_slot(&mut slot, &Value::from(4), 3, "$qty", false).unwrap();
        assert!(matches!(slot, Some(Inferred::Float)));
    }

    #[test]
    fn infer_float_then_integer_stays_float() {
        let mut slot = None;
        absorb_slot(&mut slot, &serde_json::json!(1.5), 1, "$qty", false).unwrap();
        assert!(matches!(slot, Some(Inferred::Float)));
        absorb_slot(&mut slot, &Value::from(3), 2, "$qty", false).unwrap();
        assert!(matches!(slot, Some(Inferred::Float)));
    }

    #[test]
    fn infer_nested_integer_then_float_promotes() {
        let mut slot = None;
        absorb_slot(&mut slot, &serde_json::json!({"qty": 1}), 1, "$item", false).unwrap();
        absorb_slot(
            &mut slot,
            &serde_json::json!({"qty": 1.5}),
            2,
            "$item",
            false,
        )
        .unwrap();
        match slot {
            Some(Inferred::Struct(fields)) => {
                assert!(matches!(fields[0].ty, Some(Inferred::Float)));
            }
            other => panic!("expected struct, got {other:?}"),
        }
    }

    #[test]
    fn float_after_locked_integer_names_field_and_suggests_decimals() {
        let mut slot = None;
        absorb_slot(&mut slot, &Value::from(3), 1, "$qty", false).unwrap();
        let err = absorb_slot(&mut slot, &serde_json::json!(1.5), 1025, "$qty", true).unwrap_err();
        assert!(err.contains("record 1025"), "{err}");
        assert!(err.contains("$qty"), "{err}");
        assert!(err.contains("float"), "{err}");
        assert!(err.contains("integer"), "{err}");
        assert!(err.to_ascii_lowercase().contains("decimal"), "{err}");
    }

    #[test]
    fn all_null_field_becomes_utf8() {
        let mut fields = vec![InferredField {
            name: "note".into(),
            ty: None,
        }];
        absorb_row(&mut fields, &serde_json::json!({"note": null}), 1, false).unwrap();
        assert!(!fields_complete(&fields));
        fill_unknown_utf8(&mut fields);
        assert!(matches!(fields[0].ty, Some(Inferred::Utf8)));
    }
}
