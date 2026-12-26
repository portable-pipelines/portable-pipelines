//! SQLITE WRITE — JSON object records become rows in a SQLite table.
//!
//! Syntax: `sqlite write <path> <table> [APPEND|REPLACE]`. APPEND is the
//! default. Must not be first. Copies each record through when the primary
//! output is connected, like `>`. The schema is inferred from the first
//! object's keys; each field's type is the first non-null value. Extra keys
//! are ignored. Integer and float in one field become REAL. Booleans become
//! INTEGER 0 or 1. Nested arrays and objects become TEXT (compact JSON).

use pipe_core::{StageCtx, StreamId};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params_from_iter, Connection};
use serde_json::Value;

use crate::json_row::ensure_json_object;
use crate::sqlite_stage::quote_ident;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColType {
    Bool,
    Integer,
    Real,
    Text,
    Json,
}

impl ColType {
    fn sql_name(self) -> &'static str {
        match self {
            Self::Bool | Self::Integer => "INTEGER",
            Self::Real => "REAL",
            Self::Text | Self::Json => "TEXT",
        }
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Bool => "boolean",
            Self::Integer => "integer",
            Self::Real => "float",
            Self::Text => "string",
            Self::Json => "object",
        }
    }
}

struct InferredField {
    name: String,
    ty: Option<ColType>,
}

#[derive(Clone, Debug)]
pub struct SqliteWriteSpec {
    pub path: String,
    pub table: String,
    pub replace: bool,
}

pub fn parse_write(args: &[String]) -> Result<SqliteWriteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("WRITE needs a path".into());
    }
    let path = args[0].clone();
    let table = match args.get(1) {
        Some(t) if !t.is_empty() => t.clone(),
        _ => return Err("WRITE needs a table".into()),
    };
    let replace = match args.get(2).map(|s| s.as_str()) {
        None => false,
        Some(tok) => match tok.to_ascii_uppercase().as_str() {
            "APPEND" => false,
            "REPLACE" => true,
            _ => {
                return Err(format!("unrecognized operand {tok} (APPEND or REPLACE)"));
            }
        },
    };
    if args.len() > 3 {
        return Err(format!("unrecognized operand {}", args[3]));
    }
    Ok(SqliteWriteSpec {
        path,
        table,
        replace,
    })
}

pub fn run_sqlite_write(ctx: &mut StageCtx, spec: SqliteWriteSpec) {
    if !ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("SQLITE WRITE must not be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("SQLITE WRITE: only the primary input may be connected");
            return;
        }
    }
    for stream in ctx.connected_outputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("SQLITE WRITE has no secondary output");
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

    while let Ok(Some(mut rec)) = ctx.read() {
        recno += 1;
        let value = match ensure_json_object(&mut rec) {
            Ok(v) => v,
            Err(e) => {
                ctx.fail(format!("SQLITE WRITE: {e}"));
                return;
            }
        };
        if copy && ctx.write(rec).is_err() {
            return;
        }
        if fields.is_empty() {
            fields = fields_from_first_object(value.as_ref());
            if fields.is_empty() {
                ctx.fail("SQLITE WRITE: first record has no fields");
                return;
            }
        }
        if let Err(e) = absorb_row(&mut fields, value.as_ref(), recno) {
            ctx.fail(format!("SQLITE WRITE: {e}"));
            return;
        }
        pending.push((recno, value.as_ref().clone()));
    }

    if let Err(e) = write_rows(&spec, &mut fields, &pending) {
        ctx.fail(e);
    }
}

fn fields_from_first_object(value: &Value) -> Vec<InferredField> {
    let map = value.as_object().unwrap();
    map.keys()
        .map(|k| InferredField {
            name: k.clone(),
            ty: None,
        })
        .collect()
}

fn absorb_row(fields: &mut [InferredField], row: &Value, recno: u64) -> Result<(), String> {
    let map = row.as_object().unwrap();
    for field in fields.iter_mut() {
        let path = format!("${}", field.name);
        if let Some(v) = map.get(&field.name) {
            absorb_slot(&mut field.ty, v, recno, &path)?;
        }
    }
    Ok(())
}

fn absorb_slot(
    slot: &mut Option<ColType>,
    value: &Value,
    recno: u64,
    path: &str,
) -> Result<(), String> {
    if value.is_null() {
        return Ok(());
    }
    let incoming = infer_value(value);
    match slot {
        None => {
            *slot = Some(incoming);
            Ok(())
        }
        Some(ColType::Integer) if incoming == ColType::Real => {
            *slot = Some(ColType::Real);
            Ok(())
        }
        Some(ColType::Real) if incoming == ColType::Integer || incoming == ColType::Real => Ok(()),
        Some(have) if *have == incoming => Ok(()),
        Some(have) => Err(format!(
            "field {path} on record {recno} is a {}; expected {}",
            json_kind(value),
            have.type_name()
        )),
    }
}

fn infer_value(value: &Value) -> ColType {
    match value {
        Value::Bool(_) => ColType::Bool,
        Value::Number(n) if n.as_i64().is_some() => ColType::Integer,
        Value::Number(_) => ColType::Real,
        Value::String(_) => ColType::Text,
        Value::Array(_) | Value::Object(_) => ColType::Json,
        Value::Null => ColType::Text,
    }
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

fn fill_unknown_text(fields: &mut [InferredField]) {
    for f in fields {
        if f.ty.is_none() {
            f.ty = Some(ColType::Text);
        }
    }
}

fn write_rows(
    spec: &SqliteWriteSpec,
    fields: &mut [InferredField],
    pending: &[(u64, Value)],
) -> Result<(), String> {
    fill_unknown_text(fields);
    let conn =
        Connection::open(&spec.path).map_err(|e| format!("file write {}: {e}", spec.path))?;
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("file write {}: {e}", spec.path))?;

    if spec.replace {
        let drop_sql = format!("DROP TABLE IF EXISTS {}", quote_ident(&spec.table));
        tx.execute(&drop_sql, [])
            .map_err(|e| format!("SQLITE WRITE: {e}"))?;
    }

    let existing = table_columns(&tx, &spec.table)?;
    let col_names: Vec<String> = match existing {
        Some(cols) => cols,
        None => {
            if pending.is_empty() {
                tx.commit()
                    .map_err(|e| format!("file write {}: {e}", spec.path))?;
                return Ok(());
            }
            let create = create_sql(&spec.table, fields);
            tx.execute(&create, [])
                .map_err(|e| format!("SQLITE WRITE: {e}"))?;
            fields.iter().map(|f| f.name.clone()).collect()
        }
    };

    if pending.is_empty() {
        tx.commit()
            .map_err(|e| format!("file write {}: {e}", spec.path))?;
        return Ok(());
    }

    let placeholders: String = (0..col_names.len())
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    let quoted_cols: String = col_names
        .iter()
        .map(|c| quote_ident(c))
        .collect::<Vec<_>>()
        .join(", ");
    let insert_sql = format!(
        "INSERT INTO {} ({quoted_cols}) VALUES ({placeholders})",
        quote_ident(&spec.table)
    );
    {
        let mut stmt = tx
            .prepare(&insert_sql)
            .map_err(|e| format!("SQLITE WRITE: {e}"))?;
        for (recno, row) in pending {
            let binds = bind_row(fields, &col_names, row, *recno)?;
            stmt.execute(params_from_iter(binds.iter()))
                .map_err(|e| format!("SQLITE WRITE: {e}"))?;
        }
    }
    tx.commit()
        .map_err(|e| format!("file write {}: {e}", spec.path))?;
    Ok(())
}

fn table_columns(conn: &Connection, table: &str) -> Result<Option<Vec<String>>, String> {
    let sql = format!("PRAGMA table_info({})", quote_ident(table));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("SQLITE WRITE: {e}"))?;
    let mut rows = stmt.query([]).map_err(|e| format!("SQLITE WRITE: {e}"))?;
    let mut cols = Vec::new();
    while let Some(row) = rows.next().map_err(|e| format!("SQLITE WRITE: {e}"))? {
        let name: String = row.get(1).map_err(|e| format!("SQLITE WRITE: {e}"))?;
        cols.push(name);
    }
    if cols.is_empty() {
        Ok(None)
    } else {
        Ok(Some(cols))
    }
}

fn create_sql(table: &str, fields: &[InferredField]) -> String {
    let cols: String = fields
        .iter()
        .map(|f| {
            let ty = f.ty.unwrap_or(ColType::Text).sql_name();
            format!("{} {ty}", quote_ident(&f.name))
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("CREATE TABLE {} ({cols})", quote_ident(table))
}

fn bind_row(
    fields: &[InferredField],
    col_names: &[String],
    row: &Value,
    recno: u64,
) -> Result<Vec<SqlValue>, String> {
    let map = row.as_object().unwrap();
    let mut out = Vec::with_capacity(col_names.len());
    for name in col_names {
        let ty = fields.iter().find(|f| f.name == *name).and_then(|f| f.ty);
        match map.get(name) {
            None | Some(Value::Null) => out.push(SqlValue::Null),
            Some(v) => out.push(json_to_sql(v, ty, name, recno)?),
        }
    }
    Ok(out)
}

fn json_to_sql(
    value: &Value,
    ty: Option<ColType>,
    name: &str,
    recno: u64,
) -> Result<SqlValue, String> {
    let path = format!("${name}");
    match (ty, value) {
        (_, Value::Null) => Ok(SqlValue::Null),
        (Some(ColType::Bool), Value::Bool(b)) => Ok(SqlValue::Integer(if *b { 1 } else { 0 })),
        (Some(ColType::Integer), Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Ok(SqlValue::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Ok(SqlValue::Real(f))
            } else {
                Err(format!(
                    "field {path} on record {recno} is a {}; expected integer",
                    json_kind(value)
                ))
            }
        }
        (Some(ColType::Real), Value::Number(n)) => {
            let f = n.as_f64().ok_or_else(|| {
                format!(
                    "field {path} on record {recno} is a {}; expected float",
                    json_kind(value)
                )
            })?;
            Ok(SqlValue::Real(f))
        }
        (Some(ColType::Text), Value::String(s)) => Ok(SqlValue::Text(s.clone())),
        (Some(ColType::Json), Value::Array(_) | Value::Object(_)) => {
            let text = serde_json::to_string(value)
                .map_err(|e| format!("SQLITE WRITE: cannot write JSON ({e})"))?;
            Ok(SqlValue::Text(text))
        }
        (None, _) => json_to_sql_loose(value),
        (Some(have), other) => Err(format!(
            "field {path} on record {recno} is a {}; expected {}",
            json_kind(other),
            have.type_name()
        )),
    }
}

fn json_to_sql_loose(value: &Value) -> Result<SqlValue, String> {
    match value {
        Value::Null => Ok(SqlValue::Null),
        Value::Bool(b) => Ok(SqlValue::Integer(if *b { 1 } else { 0 })),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(SqlValue::Integer(i))
            } else if let Some(f) = n.as_f64() {
                Ok(SqlValue::Real(f))
            } else {
                Ok(SqlValue::Text(n.to_string()))
            }
        }
        Value::String(s) => Ok(SqlValue::Text(s.clone())),
        Value::Array(_) | Value::Object(_) => {
            let text = serde_json::to_string(value)
                .map_err(|e| format!("SQLITE WRITE: cannot write JSON ({e})"))?;
            Ok(SqlValue::Text(text))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_write_defaults_to_append() {
        let spec = parse_write(&["out.db".into(), "orders".into()]).unwrap();
        assert_eq!(spec.path, "out.db");
        assert_eq!(spec.table, "orders");
        assert!(!spec.replace);
        let spec = parse_write(&["out.db".into(), "orders".into(), "append".into()]).unwrap();
        assert!(!spec.replace);
        let spec = parse_write(&["out.db".into(), "orders".into(), "REPLACE".into()]).unwrap();
        assert!(spec.replace);
        let spec = parse_write(&["out.db".into(), "orders".into(), "replace".into()]).unwrap();
        assert!(spec.replace);
        assert!(parse_write(&[]).unwrap_err().contains("path"));
        assert!(parse_write(&["out.db".into()])
            .unwrap_err()
            .contains("table"));
        assert!(
            parse_write(&["out.db".into(), "orders".into(), "SNAPPY".into()])
                .unwrap_err()
                .contains("APPEND or REPLACE")
        );
        assert!(parse_write(&[
            "out.db".into(),
            "orders".into(),
            "APPEND".into(),
            "extra".into()
        ])
        .unwrap_err()
        .contains("unrecognized"));
    }
}
