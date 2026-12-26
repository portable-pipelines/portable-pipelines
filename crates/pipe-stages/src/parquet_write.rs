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

use arrow_schema::{Schema, SchemaRef};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, GzipLevel, ZstdLevel};
use parquet::file::properties::WriterProperties;
use pipe_core::{StageCtx, StreamId};
use serde_json::Value;

use crate::arrow_infer::{
    absorb_row, fields_complete, fields_from_first_object, fill_unknown_utf8, rows_to_batch,
    schema_from_fields, InferredField, WRITE_BATCH_ROWS,
};
use crate::json_row::ensure_json_object;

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
            fields = fields_from_first_object(value.as_ref());
        }
        if let Err(e) = absorb_row(&mut fields, value.as_ref(), recno, schema_locked) {
            ctx.fail(format!("PARQUET WRITE: {e}"));
            return;
        }
        pending.push((recno, value.as_ref().clone()));
        if !schema_locked && fields_complete(&fields) && pending.len() >= WRITE_BATCH_ROWS {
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
            if pending.len() >= WRITE_BATCH_ROWS {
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
        .set_max_row_group_row_count(Some(WRITE_BATCH_ROWS))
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
        .set_max_row_group_row_count(Some(WRITE_BATCH_ROWS))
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
}
