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
use std::path::Path;

use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::arrow::ProjectionMask;
use pipe_core::{StageCtx, StreamId};
use serde_json::Value;

use crate::arrow_json::{emit_batch_rows, parse_reader_args};
use crate::part_files::collect_part_files;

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
    let (path, columns) = parse_reader_args(args)?;
    Ok(ParquetSpec { path, columns })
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
        let parts = match collect_part_files(Path::new(&spec.path), is_parquet_name) {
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
    } else {
        let _ = read_parquet_file(ctx, Path::new(&spec.path), &spec.columns, &[]);
    }
}

fn is_parquet_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".parquet")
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
        if !emit_batch_rows(ctx, &batch, columns, partitions, "PARQUET") {
            return false;
        }
    }
    true
}

fn file_read_err(path: &str, err: &impl std::fmt::Display) -> String {
    format!("file read {path}: {err}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part_files::skip_entry_name;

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
}
