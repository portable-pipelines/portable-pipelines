//! ARROW WRITE — JSON object records become an Arrow IPC file or stream.
//!
//! Syntax: `arrow write <path> [LZ4|ZSTD|UNCOMPRESSED] [STREAM]`.
//! Uncompressed IPC file format is the default. STREAM and a codec may
//! appear in either order. Must not be first. Copies each record through
//! when the primary output is connected, like `>`. The schema is inferred
//! from the first non-null value of each field; a field that stays null is
//! optional UTF-8. Extra keys are ignored. Integer and float in one field
//! become float before the first batch is written. Other type mismatches
//! fail the stage.

use std::fs::File;
use std::sync::Arc;

use arrow_array::RecordBatch;
use arrow_ipc::writer::{FileWriter, IpcWriteOptions, StreamWriter};
use arrow_ipc::CompressionType;
use arrow_schema::{Schema, SchemaRef};
use pipe_core::{StageCtx, StreamId};
use serde_json::Value;

use crate::arrow_infer::{
    absorb_row, fields_complete, fields_from_first_object, fill_unknown_utf8, rows_to_batch,
    schema_from_fields, InferredField, WRITE_BATCH_ROWS,
};
use crate::json_row::ensure_json_object;

#[derive(Clone, Debug)]
pub struct ArrowWriteSpec {
    pub path: String,
    pub compression: Option<CompressionType>,
    pub stream: bool,
}

pub fn parse_write(args: &[String]) -> Result<ArrowWriteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("WRITE needs a path".into());
    }
    let path = args[0].clone();
    let mut compression = None;
    let mut compression_set = false;
    let mut stream = false;
    for tok in &args[1..] {
        let upper = tok.to_ascii_uppercase();
        if upper == "STREAM" {
            if stream {
                return Err(format!(
                    "unrecognized operand {tok} (LZ4, ZSTD, UNCOMPRESSED, or STREAM)"
                ));
            }
            stream = true;
            continue;
        }
        match parse_compression(tok) {
            Ok(c) => {
                if compression_set {
                    return Err(format!(
                        "unrecognized operand {tok} (LZ4, ZSTD, UNCOMPRESSED, or STREAM)"
                    ));
                }
                compression = c;
                compression_set = true;
            }
            Err(_) => {
                return Err(format!(
                    "unrecognized operand {tok} (LZ4, ZSTD, UNCOMPRESSED, or STREAM)"
                ));
            }
        }
    }
    Ok(ArrowWriteSpec {
        path,
        compression,
        stream,
    })
}

fn parse_compression(tok: &str) -> Result<Option<CompressionType>, String> {
    match tok.to_ascii_uppercase().as_str() {
        "LZ4" => Ok(Some(CompressionType::LZ4_FRAME)),
        "ZSTD" => Ok(Some(CompressionType::ZSTD)),
        "UNCOMPRESSED" => Ok(None),
        _ => Err(format!(
            "unrecognized compression {tok} (LZ4, ZSTD, or UNCOMPRESSED)"
        )),
    }
}

enum IpcSink {
    File(FileWriter<File>),
    Stream(StreamWriter<File>),
}

impl IpcSink {
    fn write(&mut self, batch: &RecordBatch) -> Result<(), String> {
        let r = match self {
            Self::File(w) => w.write(batch),
            Self::Stream(w) => w.write(batch),
        };
        r.map_err(|e| e.to_string())
    }

    fn finish(mut self) -> Result<(), String> {
        let r = match &mut self {
            Self::File(w) => w.finish(),
            Self::Stream(w) => w.finish(),
        };
        r.map_err(|e| e.to_string())
    }
}

pub fn run_arrow_write(ctx: &mut StageCtx, spec: ArrowWriteSpec) {
    if !ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("ARROW WRITE must not be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("ARROW WRITE: only the primary input may be connected");
            return;
        }
    }
    for stream in ctx.connected_outputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("ARROW WRITE has no secondary output");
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
    let mut writer: Option<IpcSink> = None;
    let mut schema: Option<SchemaRef> = None;
    // Int vs float can still promote while rows are only in `pending`.
    // After the first flush the Arrow schema is fixed.
    let mut schema_locked = false;

    while let Ok(Some(mut rec)) = ctx.read() {
        recno += 1;
        let value = match ensure_json_object(&mut rec) {
            Ok(v) => v,
            Err(e) => {
                ctx.fail(format!("ARROW WRITE: {e}"));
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
            ctx.fail(format!("ARROW WRITE: {e}"));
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
    if let Err(e) = w.finish() {
        ctx.fail(format!("file write {}: {e}", spec.path));
    }
}

fn ipc_options(compression: Option<CompressionType>) -> Result<IpcWriteOptions, String> {
    let opts = IpcWriteOptions::default();
    match compression {
        None => Ok(opts),
        Some(c) => opts
            .try_with_compression(Some(c))
            .map_err(|e| e.to_string()),
    }
}

fn start_writer(
    spec: &ArrowWriteSpec,
    fields: &mut [InferredField],
) -> Result<(SchemaRef, IpcSink), String> {
    fill_unknown_utf8(fields);
    let schema = Arc::new(schema_from_fields(fields));
    let file = File::create(&spec.path).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let options =
        ipc_options(spec.compression).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let sink = if spec.stream {
        let w = StreamWriter::try_new_with_options(file, schema.as_ref(), options)
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
        IpcSink::Stream(w)
    } else {
        let w = FileWriter::try_new_with_options(file, schema.as_ref(), options)
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
        IpcSink::File(w)
    };
    Ok((schema, sink))
}

fn write_empty(spec: &ArrowWriteSpec) -> Result<(), String> {
    let schema = Schema::empty();
    let file = File::create(&spec.path).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let options =
        ipc_options(spec.compression).map_err(|e| format!("file write {}: {e}", spec.path))?;
    if spec.stream {
        let mut w = StreamWriter::try_new_with_options(file, &schema, options)
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
        w.finish()
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
    } else {
        let mut w = FileWriter::try_new_with_options(file, &schema, options)
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
        w.finish()
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
    }
    Ok(())
}

fn flush_pending(
    writer: &mut IpcSink,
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
    fn parse_write_defaults_to_uncompressed_file() {
        let spec = parse_write(&["out.arrow".into()]).unwrap();
        assert_eq!(spec.path, "out.arrow");
        assert!(spec.compression.is_none());
        assert!(!spec.stream);
        let spec = parse_write(&["out.arrow".into(), "lz4".into()]).unwrap();
        assert_eq!(spec.compression, Some(CompressionType::LZ4_FRAME));
        assert!(!spec.stream);
        let spec = parse_write(&["out.arrows".into(), "STREAM".into()]).unwrap();
        assert!(spec.stream);
        assert!(spec.compression.is_none());
        let spec = parse_write(&["out.arrow".into(), "ZSTD".into(), "stream".into()]).unwrap();
        assert_eq!(spec.compression, Some(CompressionType::ZSTD));
        assert!(spec.stream);
        let spec =
            parse_write(&["out.arrow".into(), "STREAM".into(), "UNCOMPRESSED".into()]).unwrap();
        assert!(spec.stream);
        assert!(spec.compression.is_none());
        assert!(parse_write(&[]).unwrap_err().contains("path"));
        assert!(parse_write(&["out.arrow".into(), "SNAPPY".into()])
            .unwrap_err()
            .contains("unrecognized"));
        assert!(
            parse_write(&["out.arrow".into(), "LZ4".into(), "ZSTD".into()])
                .unwrap_err()
                .contains("unrecognized")
        );
        assert!(
            parse_write(&["out.arrow".into(), "STREAM".into(), "STREAM".into()])
                .unwrap_err()
                .contains("unrecognized")
        );
    }
}
