//! ARROW — portable stage. Reads or writes Arrow IPC as JSON object records.
//!
//! Reader: `arrow <path> [$col ...]`. Must be first. The stage opens the
//! path itself, because `<` is line-oriented. A file is one Arrow IPC file
//! (`.arrow`, Feather v2 `.feather`) or IPC stream (`.arrows`). Format is
//! detected from the bytes. A folder is every `*.arrow`, `*.feather`, and
//! `*.ipc` file under it, recursively, in sorted path order. Each row is
//! one compact JSON object. An optional `$column` list selects columns; a
//! selected column that is missing becomes null. Rows are streamed one
//! batch at a time.
//!
//! Writer: `arrow write <path> [LZ4|ZSTD|UNCOMPRESSED] [STREAM]`. Must not
//! be first. Default is the IPC file format, uncompressed. Copies records
//! through when the primary output is connected.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use arrow_ipc::reader::{FileReader, StreamReader};
use pipe_core::{StageCtx, StreamId};
use serde_json::Value;

use crate::arrow_json::{emit_batch_rows, parse_reader_args};
use crate::part_files::collect_part_files;

const ARROW_MAGIC: &[u8; 6] = b"ARROW1";

#[derive(Clone, Debug)]
pub struct ArrowSpec {
    pub path: String,
    pub columns: Vec<String>,
}

pub enum ArrowOp {
    Read(ArrowSpec),
    Write(crate::arrow_write::ArrowWriteSpec),
}

pub fn arrow(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_arrow_op(&args) {
        Ok(ArrowOp::Read(spec)) => run_arrow(ctx, spec),
        Ok(ArrowOp::Write(spec)) => crate::arrow_write::run_arrow_write(ctx, spec),
        Err(e) => ctx.fail(format!("ARROW: {e}")),
    })
}

pub fn check_arrow(args: &[String]) -> Result<(), String> {
    parse_arrow_op(args).map(|_| ())
}

pub fn parse_arrow_op(args: &[String]) -> Result<ArrowOp, String> {
    if args
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case("WRITE"))
    {
        crate::arrow_write::parse_write(&args[1..]).map(ArrowOp::Write)
    } else {
        parse_arrow(args).map(ArrowOp::Read)
    }
}

pub fn parse_arrow(args: &[String]) -> Result<ArrowSpec, String> {
    let (path, columns) = parse_reader_args(args)?;
    Ok(ArrowSpec { path, columns })
}

fn run_arrow(ctx: &mut StageCtx, spec: ArrowSpec) {
    if ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("ARROW must be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("ARROW: only the primary input may be connected");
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
        let parts = match collect_part_files(Path::new(&spec.path), is_arrow_part_name) {
            Ok(p) => p,
            Err(e) => {
                ctx.fail(e);
                return;
            }
        };
        if parts.is_empty() {
            ctx.fail(format!("file read {}: no Arrow files", spec.path));
            return;
        }
        for part in parts {
            if !ctx.output_connected(StreamId::PRIMARY) {
                return;
            }
            if !read_arrow_file(ctx, &part.path, &spec.columns, &part.partitions) {
                return;
            }
        }
    } else {
        let _ = read_arrow_file(ctx, Path::new(&spec.path), &spec.columns, &[]);
    }
}

fn is_arrow_part_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".arrow") || n.ends_with(".feather") || n.ends_with(".ipc")
}

/// Returns false when the stage should stop (fail or downstream closed).
fn read_arrow_file(
    ctx: &mut StageCtx,
    path: &Path,
    columns: &[String],
    partitions: &[(String, Value)],
) -> bool {
    let path_s = path.display().to_string();
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(e) => {
            ctx.fail(format!("file read {path_s}: {e}"));
            return false;
        }
    };

    let mut magic = [0u8; 6];
    let is_ipc_file = file.read_exact(&mut magic).is_ok() && &magic == ARROW_MAGIC;
    if let Err(e) = file.seek(SeekFrom::Start(0)) {
        ctx.fail(format!("file read {path_s}: {e}"));
        return false;
    }

    if is_ipc_file {
        match FileReader::try_new(file, None) {
            Ok(reader) => emit_reader(ctx, reader, columns, partitions, &path_s),
            Err(e) => {
                ctx.fail(format!("file read {path_s}: {e}"));
                false
            }
        }
    } else {
        match StreamReader::try_new(file, None) {
            Ok(reader) => emit_reader(ctx, reader, columns, partitions, &path_s),
            Err(e) => {
                ctx.fail(format!("file read {path_s}: {e}"));
                false
            }
        }
    }
}

fn emit_reader<I>(
    ctx: &mut StageCtx,
    reader: I,
    columns: &[String],
    partitions: &[(String, Value)],
    path_s: &str,
) -> bool
where
    I: Iterator<Item = Result<arrow_array::RecordBatch, arrow_schema::ArrowError>>,
{
    for batch in reader {
        let batch = match batch {
            Ok(b) => b,
            Err(e) => {
                ctx.fail(format!("file read {path_s}: {e}"));
                return false;
            }
        };
        if !emit_batch_rows(ctx, &batch, columns, partitions, "ARROW") {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_path_and_columns() {
        let spec =
            parse_arrow(&["orders.arrow".into(), "$customer".into(), "$qty".into()]).unwrap();
        assert_eq!(spec.path, "orders.arrow");
        assert_eq!(spec.columns, vec!["customer", "qty"]);
        let spec = parse_arrow(&["orders.feather".into(), "region".into()]).unwrap();
        assert_eq!(spec.columns, vec!["region"]);
        assert!(parse_arrow(&[]).unwrap_err().contains("path is required"));
        assert!(parse_arrow(&["f.arrow".into(), "$books.0.title".into()])
            .unwrap_err()
            .contains("top-level"));
        assert!(parse_arrow(&["f.arrow".into(), "123".into()])
            .unwrap_err()
            .contains("not a field name"));
        match parse_arrow_op(&["write".into(), "out.arrow".into()]).unwrap() {
            ArrowOp::Write(w) => {
                assert_eq!(w.path, "out.arrow");
                assert!(!w.stream);
                assert!(w.compression.is_none());
            }
            ArrowOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
    }

    #[test]
    fn part_file_extensions() {
        assert!(is_arrow_part_name("rows.arrow"));
        assert!(is_arrow_part_name("rows.ARROW"));
        assert!(is_arrow_part_name("rows.feather"));
        assert!(is_arrow_part_name("rows.ipc"));
        assert!(!is_arrow_part_name("rows.arrows"));
        assert!(!is_arrow_part_name("rows.parquet"));
        assert!(!is_arrow_part_name("_SUCCESS"));
    }
}
