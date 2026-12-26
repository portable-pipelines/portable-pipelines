//! EXCEL WRITE — JSON object records become an `.xlsx` workbook.
//!
//! Syntax: `excel write <path> [SHEET <name>]`. Sheet1 is the default.
//! Must not be first. Copies each record through when the primary output
//! is connected, like `>`. Column order is first-seen field order across
//! incoming records. Nested objects and arrays become compact JSON strings.
//! Missing keys and JSON null become blank cells.

use std::collections::HashSet;

use pipe_core::{StageCtx, StreamId};
use rust_xlsxwriter::Workbook;
use serde_json::Value;

use crate::json_row::ensure_json_object;

const EXCEL_MAX_COL: usize = 16_384;
const EXCEL_MAX_ROW: u32 = 1_048_576;

#[derive(Clone, Debug)]
pub struct ExcelWriteSpec {
    pub path: String,
    pub sheet: String,
}

pub fn parse_write(args: &[String]) -> Result<ExcelWriteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("WRITE needs a path".into());
    }
    let path = args[0].clone();
    let mut sheet = None;
    let mut i = 1;
    while i < args.len() {
        let u = args[i].to_ascii_uppercase();
        if u == "SHEET" {
            if sheet.is_some() {
                return Err("SHEET was already specified".into());
            }
            i += 1;
            let s = args
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("SHEET needs a sheet name")?;
            sheet = Some(s.clone());
            i += 1;
        } else {
            return Err(format!("unrecognized operand {}", args[i]));
        }
    }
    Ok(ExcelWriteSpec {
        path,
        sheet: sheet.unwrap_or_else(|| "Sheet1".into()),
    })
}

pub fn run_excel_write(ctx: &mut StageCtx, spec: ExcelWriteSpec) {
    if !ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("EXCEL WRITE must not be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("EXCEL WRITE: only the primary input may be connected");
            return;
        }
    }
    for stream in ctx.connected_outputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("EXCEL WRITE has no secondary output");
            return;
        }
    }

    let copy = ctx.output_connected(StreamId::PRIMARY);
    if copy {
        ctx.select_output(StreamId::PRIMARY);
    }

    let mut columns: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut pending: Vec<Value> = Vec::new();

    while let Ok(Some(mut rec)) = ctx.read() {
        let value = match ensure_json_object(&mut rec) {
            Ok(v) => v,
            Err(e) => {
                ctx.fail(format!("EXCEL WRITE: {e}"));
                return;
            }
        };
        if copy && ctx.write(rec).is_err() {
            return;
        }
        if let Some(map) = value.as_object() {
            for key in map.keys() {
                if seen.insert(key.clone()) {
                    columns.push(key.clone());
                }
            }
        }
        pending.push(value.as_ref().clone());
    }

    if let Err(e) = write_workbook(&spec, &columns, &pending) {
        ctx.fail(e);
    }
}

fn write_workbook(spec: &ExcelWriteSpec, columns: &[String], rows: &[Value]) -> Result<(), String> {
    if columns.len() > EXCEL_MAX_COL {
        return Err(format!(
            "EXCEL WRITE: too many columns for an Excel worksheet ({})",
            columns.len()
        ));
    }
    let data_rows = u32::try_from(rows.len()).unwrap_or(u32::MAX);
    if data_rows.saturating_add(1) > EXCEL_MAX_ROW {
        return Err("EXCEL WRITE: too many rows for an Excel worksheet".into());
    }

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .set_name(&spec.sheet)
        .map(|_| ())
        .map_err(|e| format!("file write {}: {e}", spec.path))?;

    if !columns.is_empty() {
        for (i, name) in columns.iter().enumerate() {
            let col = u16::try_from(i).map_err(|_| {
                format!("EXCEL WRITE: too many columns for an Excel worksheet ({i})")
            })?;
            sheet
                .write_string(0, col, name)
                .map(|_| ())
                .map_err(|e| format!("file write {}: {e}", spec.path))?;
        }
        for (r, row) in rows.iter().enumerate() {
            let excel_row = u32::try_from(r + 1)
                .map_err(|_| "EXCEL WRITE: too many rows for an Excel worksheet".to_string())?;
            let map = row.as_object().unwrap();
            for (i, name) in columns.iter().enumerate() {
                let col = u16::try_from(i).unwrap();
                match map.get(name) {
                    None | Some(Value::Null) => {}
                    Some(v) => write_cell(sheet, excel_row, col, v, &spec.path)?,
                }
            }
        }
    }

    workbook
        .save(&spec.path)
        .map_err(|e| format!("file write {}: {e}", spec.path))?;
    Ok(())
}

fn write_cell(
    sheet: &mut rust_xlsxwriter::Worksheet,
    row: u32,
    col: u16,
    value: &Value,
    path: &str,
) -> Result<(), String> {
    let r = match value {
        Value::Null => return Ok(()),
        Value::Bool(b) => sheet.write_boolean(row, col, *b),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                sheet.write_number(row, col, i as f64)
            } else if let Some(u) = n.as_u64() {
                sheet.write_number(row, col, u as f64)
            } else if let Some(f) = n.as_f64() {
                if f.is_finite() {
                    sheet.write_number(row, col, f)
                } else {
                    return Ok(());
                }
            } else {
                sheet.write_string(row, col, n.to_string())
            }
        }
        Value::String(s) => sheet.write_string(row, col, s),
        Value::Array(_) | Value::Object(_) => {
            let text = serde_json::to_string(value)
                .map_err(|e| format!("EXCEL WRITE: cannot write JSON ({e})"))?;
            sheet.write_string(row, col, &text)
        }
    };
    r.map(|_| ()).map_err(|e| format!("file write {path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_write_defaults_to_sheet1() {
        let spec = parse_write(&["out.xlsx".into()]).unwrap();
        assert_eq!(spec.path, "out.xlsx");
        assert_eq!(spec.sheet, "Sheet1");
        let spec = parse_write(&["out.xlsx".into(), "sheet".into(), "orders".into()]).unwrap();
        assert_eq!(spec.sheet, "orders");
        let spec = parse_write(&["out.xlsx".into(), "SHEET".into(), "west".into()]).unwrap();
        assert_eq!(spec.sheet, "west");
        assert!(parse_write(&[]).unwrap_err().contains("path"));
        assert!(parse_write(&["out.xlsx".into(), "SHEET".into()])
            .unwrap_err()
            .contains("SHEET needs"));
        assert!(parse_write(&["out.xlsx".into(), "SNAPPY".into()])
            .unwrap_err()
            .contains("unrecognized"));
        assert!(parse_write(&[
            "out.xlsx".into(),
            "SHEET".into(),
            "a".into(),
            "SHEET".into(),
            "b".into()
        ])
        .unwrap_err()
        .contains("already"));
    }
}
