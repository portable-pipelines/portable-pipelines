//! EXCEL — portable stage. Reads or writes a workbook as JSON object records.
//!
//! Reader: `excel <path> [SHEET <sheet>] [RANGE <A1:Z99>] [NOHEADERS]`. Must
//! be first. The stage opens the path itself, because `<` is line-oriented.
//! `calamine` auto-detects `.xlsx`, `.xls`, `.xlsb`, and `.ods`. SHEET is an
//! exact worksheet name, or a 1-based sheet index when that token is not
//! also a sheet name. RANGE is an A1 cell range inside the selected sheet.
//! The first row of the sheet (or RANGE) supplies JSON field names unless
//! NOHEADERS is set. Blank header cells become `colN`; duplicate headers
//! keep the first name and suffix later ones `_2`, `_3`, and so on.
//!
//! Writer: `excel write <path> [SHEET <name>]`. Must not be first. Copies
//! records through when the primary output is connected.

use std::collections::HashSet;
use std::path::Path;

use calamine::{open_workbook_auto, CellErrorType, Data, Reader};
use pipe_core::{StageCtx, StreamId};
use serde_json::{Map, Number, Value};

use crate::json_row::record_from_json_object;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellRange {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

#[derive(Clone, Debug)]
pub struct ExcelSpec {
    pub path: String,
    pub sheet: Option<String>,
    pub range: Option<CellRange>,
    pub noheaders: bool,
}

pub enum ExcelOp {
    Read(ExcelSpec),
    Write(crate::excel_write::ExcelWriteSpec),
}

pub fn excel(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_excel_op(&args) {
        Ok(ExcelOp::Read(spec)) => run_excel(ctx, spec),
        Ok(ExcelOp::Write(spec)) => crate::excel_write::run_excel_write(ctx, spec),
        Err(e) => ctx.fail(format!("EXCEL: {e}")),
    })
}

pub fn check_excel(args: &[String]) -> Result<(), String> {
    parse_excel_op(args).map(|_| ())
}

pub fn parse_excel_op(args: &[String]) -> Result<ExcelOp, String> {
    if args
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case("WRITE"))
    {
        crate::excel_write::parse_write(&args[1..]).map(ExcelOp::Write)
    } else {
        parse_excel(args).map(ExcelOp::Read)
    }
}

pub fn parse_excel(args: &[String]) -> Result<ExcelSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("path is required".into());
    }
    let path = args[0].clone();
    let mut sheet = None;
    let mut range = None;
    let mut noheaders = false;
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
                .ok_or("SHEET needs a sheet name or 1-based index")?;
            sheet = Some(s.clone());
            i += 1;
        } else if u == "RANGE" {
            if range.is_some() {
                return Err("RANGE was already specified".into());
            }
            i += 1;
            let s = args
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("RANGE needs an A1:B2 cell range")?;
            range = Some(parse_a1_range(s)?);
            i += 1;
        } else if u == "NOHEADERS" {
            if noheaders {
                return Err("NOHEADERS was already specified".into());
            }
            noheaders = true;
            i += 1;
        } else {
            return Err(format!("unrecognized operand {}", args[i]));
        }
    }
    Ok(ExcelSpec {
        path,
        sheet,
        range,
        noheaders,
    })
}

const EXCEL_MAX_COL: u32 = 16_384;
const EXCEL_MAX_ROW: u32 = 1_048_576;

pub fn parse_a1_range(s: &str) -> Result<CellRange, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("RANGE needs an A1:B2 cell range".into());
    }
    let (left, right) = match s.split_once(':') {
        Some((a, b)) => (a, b),
        None => (s, s),
    };
    if left.is_empty() || right.is_empty() {
        return Err(format!("invalid RANGE {s}"));
    }
    let (start_row, start_col) = parse_a1_cell(left).map_err(|_| format!("invalid RANGE {s}"))?;
    let (end_row, end_col) = parse_a1_cell(right).map_err(|_| format!("invalid RANGE {s}"))?;
    if start_row > end_row || start_col > end_col {
        return Err(format!("invalid RANGE {s}"));
    }
    Ok(CellRange {
        start_row,
        start_col,
        end_row,
        end_col,
    })
}

fn parse_a1_cell(s: &str) -> Result<(u32, u32), String> {
    let s = s.trim().trim_start_matches('$');
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == 0 {
        return Err(format!("invalid RANGE cell {s}"));
    }
    let col = excel_col(&s[..i])?;
    let rest = s[i..].trim_start_matches('$');
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid RANGE cell {s}"));
    }
    let row_1: u32 = rest
        .parse()
        .map_err(|_| format!("invalid RANGE cell {s}"))?;
    if row_1 == 0 || row_1 > EXCEL_MAX_ROW {
        return Err(format!("invalid RANGE cell {s}"));
    }
    Ok((row_1 - 1, col - 1))
}

fn excel_col(s: &str) -> Result<u32, String> {
    let mut n = 0u32;
    for c in s.chars() {
        let c = c.to_ascii_uppercase();
        if !c.is_ascii_uppercase() {
            return Err(format!("invalid RANGE column {s}"));
        }
        n = n
            .checked_mul(26)
            .and_then(|x| x.checked_add(u32::from(c) - u32::from('A') + 1))
            .ok_or_else(|| format!("invalid RANGE column {s}"))?;
    }
    if n == 0 || n > EXCEL_MAX_COL {
        return Err(format!("invalid RANGE column {s}"));
    }
    Ok(n)
}

fn run_excel(ctx: &mut StageCtx, spec: ExcelSpec) {
    if ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("EXCEL must be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("EXCEL: only the primary input may be connected");
            return;
        }
    }
    if !ctx.output_connected(StreamId::PRIMARY) {
        return;
    }

    if !Path::new(&spec.path).is_file() {
        match std::fs::metadata(&spec.path) {
            Ok(_) => {
                ctx.fail(format!("file read {}: not a workbook file", spec.path));
            }
            Err(e) => ctx.fail(format!("file read {}: {e}", spec.path)),
        }
        return;
    }

    let mut workbook = match open_workbook_auto(&spec.path) {
        Ok(w) => w,
        Err(e) => {
            ctx.fail(format!("file read {}: {e}", spec.path));
            return;
        }
    };

    let names = workbook.sheet_names();
    let sheet_name = match resolve_sheet(&names, spec.sheet.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            ctx.fail(format!("EXCEL: {e}"));
            return;
        }
    };

    let used = match workbook.worksheet_range(&sheet_name) {
        Ok(r) => r,
        Err(e) => {
            ctx.fail(format!("EXCEL: {e}"));
            return;
        }
    };

    let (start, end) = match spec.range {
        Some(r) => ((r.start_row, r.start_col), (r.end_row, r.end_col)),
        None => match (used.start(), used.end()) {
            (Some(s), Some(e)) => (s, e),
            _ => return,
        },
    };

    let width = end.1.saturating_sub(start.1) as usize + 1;
    if width == 0 {
        return;
    }

    ctx.select_output(StreamId::PRIMARY);

    let header_row: Vec<Data> = (start.1..=end.1)
        .map(|c| cell_at(&used, start.0, c))
        .collect();
    let names = header_names(&header_row, spec.noheaders);
    let first_data_row = if spec.noheaders { start.0 } else { start.0 + 1 };
    if first_data_row > end.0 {
        return;
    }

    for row in first_data_row..=end.0 {
        let mut map = Map::new();
        for (i, name) in names.iter().enumerate() {
            let col = start.1 + i as u32;
            let value = cell_to_json(&cell_at(&used, row, col));
            map.insert(name.clone(), value);
        }
        let rec = match record_from_json_object(Value::Object(map)) {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("EXCEL: {e}"));
                return;
            }
        };
        if ctx.write(rec).is_err() {
            return;
        }
    }
}

pub(crate) fn resolve_sheet(names: &[String], want: Option<&str>) -> Result<String, String> {
    if names.is_empty() {
        return Err("workbook has no worksheets".into());
    }
    match want {
        None => Ok(names[0].clone()),
        Some(s) => {
            if names.iter().any(|n| n == s) {
                return Ok(s.to_string());
            }
            if let Ok(idx) = s.parse::<usize>() {
                if idx >= 1 && idx <= names.len() {
                    return Ok(names[idx - 1].clone());
                }
            }
            Err(format!("sheet {s} not found"))
        }
    }
}

fn cell_at(range: &calamine::Range<Data>, row: u32, col: u32) -> Data {
    range.get_value((row, col)).cloned().unwrap_or(Data::Empty)
}

pub(crate) fn header_names(cells: &[Data], noheaders: bool) -> Vec<String> {
    if noheaders {
        return (1..=cells.len()).map(|i| format!("col{i}")).collect();
    }
    let mut used = HashSet::new();
    let mut names = Vec::with_capacity(cells.len());
    for (i, cell) in cells.iter().enumerate() {
        let mut base = header_text(cell);
        if base.is_empty() {
            base = format!("col{}", i + 1);
        }
        let mut name = base.clone();
        let mut n = 2u32;
        while !used.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        names.push(name);
    }
    names
}

fn header_text(cell: &Data) -> String {
    match cell {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => match json_from_f64(*f) {
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        },
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => datetime_to_iso(dt),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
    }
}

pub(crate) fn cell_to_json(cell: &Data) -> Value {
    match cell {
        Data::Empty => Value::Null,
        Data::Int(i) => Value::Number((*i).into()),
        Data::Float(f) => json_from_f64(*f),
        Data::String(s) => Value::String(s.clone()),
        Data::Bool(b) => Value::Bool(*b),
        Data::DateTime(dt) => Value::String(datetime_to_iso(dt)),
        Data::DateTimeIso(s) => Value::String(s.clone()),
        Data::DurationIso(s) => Value::String(s.clone()),
        Data::Error(e) => Value::String(error_text(e)),
    }
}

pub(crate) fn json_from_f64(f: f64) -> Value {
    if !f.is_finite() {
        return Value::Null;
    }
    if f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        let i = f as i64;
        if i as f64 == f {
            return Value::Number(i.into());
        }
    }
    Number::from_f64(f)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn datetime_to_iso(dt: &calamine::ExcelDateTime) -> String {
    if dt.is_duration() {
        return duration_to_iso(dt.as_f64());
    }
    let (year, month, day, hour, min, sec, milli) = dt.to_ymd_hms_milli();
    if hour == 0 && min == 0 && sec == 0 && milli == 0 {
        format!("{year:04}-{month:02}-{day:02}")
    } else if milli == 0 {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}")
    } else {
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{milli:03}")
    }
}

fn duration_to_iso(serial_days: f64) -> String {
    let total_ms = (serial_days * 86_400_000.0).round() as i64;
    let sign = if total_ms < 0 { "-" } else { "" };
    let mut ms = total_ms.unsigned_abs();
    let hours = ms / 3_600_000;
    ms %= 3_600_000;
    let mins = ms / 60_000;
    ms %= 60_000;
    let secs = ms / 1_000;
    ms %= 1_000;
    if hours == 0 && mins == 0 && secs == 0 && ms == 0 {
        return format!("{sign}PT0S");
    }
    let mut out = format!("{sign}PT");
    if hours > 0 {
        out.push_str(&format!("{hours}H"));
    }
    if mins > 0 {
        out.push_str(&format!("{mins}M"));
    }
    if secs > 0 || ms > 0 {
        if ms > 0 {
            out.push_str(&format!("{secs}.{ms:03}S"));
        } else {
            out.push_str(&format!("{secs}S"));
        }
    }
    out
}

fn error_text(e: &CellErrorType) -> String {
    match e {
        CellErrorType::Div0 => "#DIV/0!".into(),
        CellErrorType::NA => "#N/A".into(),
        CellErrorType::Name => "#NAME?".into(),
        CellErrorType::Null => "#NULL!".into(),
        CellErrorType::Num => "#NUM!".into(),
        CellErrorType::Ref => "#REF!".into(),
        CellErrorType::Value => "#VALUE!".into(),
        CellErrorType::GettingData => "#GETTING_DATA".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{ExcelDateTime, ExcelDateTimeType};

    #[test]
    fn parse_path_and_options() {
        let spec = parse_excel(&["orders.xlsx".into()]).unwrap();
        assert_eq!(spec.path, "orders.xlsx");
        assert!(spec.sheet.is_none());
        assert!(spec.range.is_none());
        assert!(!spec.noheaders);

        let spec = parse_excel(&[
            "orders.xlsx".into(),
            "SHEET".into(),
            "west".into(),
            "RANGE".into(),
            "A1:C10".into(),
            "NOHEADERS".into(),
        ])
        .unwrap();
        assert_eq!(spec.sheet.as_deref(), Some("west"));
        assert!(spec.noheaders);
        let r = spec.range.unwrap();
        assert_eq!(r.start_row, 0);
        assert_eq!(r.start_col, 0);
        assert_eq!(r.end_row, 9);
        assert_eq!(r.end_col, 2);

        assert!(parse_excel(&[]).unwrap_err().contains("path is required"));
        assert!(parse_excel(&["f.xlsx".into(), "SHEET".into()])
            .unwrap_err()
            .contains("SHEET needs"));
        assert!(parse_excel(&["f.xlsx".into(), "RANGE".into()])
            .unwrap_err()
            .contains("RANGE needs"));
        assert!(parse_excel(&["f.xlsx".into(), "extra".into()])
            .unwrap_err()
            .contains("unrecognized"));
        assert!(
            parse_excel(&["f.xlsx".into(), "NOHEADERS".into(), "noheaders".into()])
                .unwrap_err()
                .contains("already")
        );
    }

    #[test]
    fn write_is_not_a_reader() {
        match parse_excel_op(&["write".into(), "out.xlsx".into()]).unwrap() {
            ExcelOp::Write(w) => {
                assert_eq!(w.path, "out.xlsx");
                assert_eq!(w.sheet, "Sheet1");
            }
            ExcelOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
        match parse_excel_op(&[
            "WRITE".into(),
            "out.xlsx".into(),
            "SHEET".into(),
            "orders".into(),
        ])
        .unwrap()
        {
            ExcelOp::Write(w) => assert_eq!(w.sheet, "orders"),
            ExcelOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
    }

    #[test]
    fn a1_range_cells_and_errors() {
        let r = parse_a1_range("B2:D5").unwrap();
        assert_eq!(
            r,
            CellRange {
                start_row: 1,
                start_col: 1,
                end_row: 4,
                end_col: 3
            }
        );
        let r = parse_a1_range("A1").unwrap();
        assert_eq!(r.start_row, 0);
        assert_eq!(r.end_col, 0);
        let r = parse_a1_range("$A$1:$C$10").unwrap();
        assert_eq!(r.end_row, 9);
        assert_eq!(r.end_col, 2);
        let r = parse_a1_range("aa2:ab3").unwrap();
        assert_eq!(r.start_col, 26);
        assert_eq!(r.end_col, 27);
        assert!(parse_a1_range("C10:A1").unwrap_err().contains("invalid"));
        assert!(parse_a1_range("A0:B1").unwrap_err().contains("invalid"));
        assert!(parse_a1_range("1:10").unwrap_err().contains("invalid"));
        assert!(parse_a1_range("A:C").unwrap_err().contains("invalid"));
        assert!(parse_a1_range("A1:").unwrap_err().contains("invalid"));
    }

    #[test]
    fn resolve_sheet_prefers_name_then_index() {
        let names = vec!["orders".into(), "west".into(), "2".into()];
        assert_eq!(resolve_sheet(&names, None).unwrap(), "orders");
        assert_eq!(resolve_sheet(&names, Some("west")).unwrap(), "west");
        assert_eq!(resolve_sheet(&names, Some("1")).unwrap(), "orders");
        assert_eq!(resolve_sheet(&names, Some("2")).unwrap(), "2");
        assert_eq!(resolve_sheet(&names, Some("3")).unwrap(), "2");
        assert!(resolve_sheet(&names, Some("missing"))
            .unwrap_err()
            .contains("not found"));
        assert!(resolve_sheet(&names, Some("9"))
            .unwrap_err()
            .contains("not found"));
    }

    #[test]
    fn headers_blank_and_duplicate() {
        let cells = vec![
            Data::String("customer".into()),
            Data::Empty,
            Data::String("customer".into()),
            Data::String("qty".into()),
        ];
        assert_eq!(
            header_names(&cells, false),
            vec!["customer", "col2", "customer_2", "qty"]
        );
        assert_eq!(
            header_names(&cells, true),
            vec!["col1", "col2", "col3", "col4"]
        );
    }

    #[test]
    fn cell_types_to_json() {
        assert_eq!(cell_to_json(&Data::Empty), Value::Null);
        assert_eq!(cell_to_json(&Data::Int(3)), Value::Number(3.into()));
        assert_eq!(cell_to_json(&Data::Float(120.0)), Value::Number(120.into()));
        assert_eq!(cell_to_json(&Data::Float(1.5)).as_f64(), Some(1.5));
        assert_eq!(cell_to_json(&Data::Float(f64::NAN)), Value::Null);
        assert_eq!(cell_to_json(&Data::Float(f64::INFINITY)), Value::Null);
        assert_eq!(cell_to_json(&Data::Bool(true)), Value::Bool(true));
        assert_eq!(
            cell_to_json(&Data::String("Ann".into())),
            Value::String("Ann".into())
        );
        assert_eq!(
            cell_to_json(&Data::Error(CellErrorType::Div0)),
            Value::String("#DIV/0!".into())
        );
        assert_eq!(
            cell_to_json(&Data::Error(CellErrorType::NA)),
            Value::String("#N/A".into())
        );
        let date = ExcelDateTime::new(44927.0, ExcelDateTimeType::DateTime, false);
        assert_eq!(
            cell_to_json(&Data::DateTime(date)),
            Value::String("2023-01-01".into())
        );
        let noon = ExcelDateTime::new(44927.5, ExcelDateTimeType::DateTime, false);
        assert_eq!(
            cell_to_json(&Data::DateTime(noon)),
            Value::String("2023-01-01T12:00:00".into())
        );
        let dur = ExcelDateTime::new(1.5 / 24.0, ExcelDateTimeType::TimeDelta, false);
        assert_eq!(
            cell_to_json(&Data::DateTime(dur)),
            Value::String("PT1H30M".into())
        );
        assert_eq!(
            cell_to_json(&Data::DateTimeIso("2026-12-02".into())),
            Value::String("2026-12-02".into())
        );
    }
}
