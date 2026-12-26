//! SQLITE — portable stage. Reads or writes a SQLite file as JSON object records.
//!
//! Reader: `sqlite <path> <table>` or `sqlite <path> /SELECT .../`. Must be
//! first. The stage opens the path itself, because `<` is line-oriented. The
//! file is opened read-only so a typo never creates an empty `.db` file and a
//! reader query cannot mutate the database. A bare table name reads every row.
//! A delimited string is SQL. Each row is one compact JSON object.
//!
//! Writer: `sqlite write <path> <table> [APPEND|REPLACE]`. Must not be first.
//! APPEND is the default. Copies records through when the primary output is
//! connected.

use std::path::Path;

use pipe_core::{StageCtx, StreamId};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Number, Value};

use crate::common::{decode_dstring_text, is_delimited};
use crate::json_row::record_from_json_object;

const READ_FLAGS: OpenFlags =
    OpenFlags::SQLITE_OPEN_READ_ONLY.union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

#[derive(Clone, Debug)]
pub struct SqliteSpec {
    pub path: String,
    pub source: SqliteSource,
}

#[derive(Clone, Debug)]
pub enum SqliteSource {
    Table(String),
    Sql(String),
}

pub enum SqliteOp {
    Read(SqliteSpec),
    Write(crate::sqlite_write::SqliteWriteSpec),
}

pub fn sqlite(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_sqlite_op(&args) {
        Ok(SqliteOp::Read(spec)) => run_sqlite(ctx, spec),
        Ok(SqliteOp::Write(spec)) => crate::sqlite_write::run_sqlite_write(ctx, spec),
        Err(e) => ctx.fail(format!("SQLITE: {e}")),
    })
}

pub fn check_sqlite(args: &[String]) -> Result<(), String> {
    parse_sqlite_op(args).map(|_| ())
}

pub fn parse_sqlite_op(args: &[String]) -> Result<SqliteOp, String> {
    if args
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case("WRITE"))
    {
        crate::sqlite_write::parse_write(&args[1..]).map(SqliteOp::Write)
    } else {
        parse_sqlite(args).map(SqliteOp::Read)
    }
}

pub fn parse_sqlite(args: &[String]) -> Result<SqliteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("path is required".into());
    }
    let path = args[0].clone();
    let source = match args.get(1) {
        None => return Err("table name or SQL query is required".into()),
        Some(tok) if tok.is_empty() => {
            return Err("table name or SQL query is required".into());
        }
        Some(tok) if is_delimited(tok) => {
            let sql = decode_dstring_text(tok)?;
            let sql = sql.trim().to_string();
            if sql.is_empty() {
                return Err("SQL query is empty".into());
            }
            SqliteSource::Sql(sql)
        }
        Some(tok) => SqliteSource::Table(tok.clone()),
    };
    if args.len() > 2 {
        return Err(format!("unrecognized operand {}", args[2]));
    }
    Ok(SqliteSpec { path, source })
}

/// Quote a SQLite identifier (double quotes, doubled interior quotes).
pub(crate) fn quote_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    out.push('"');
    for c in name.chars() {
        if c == '"' {
            out.push_str("\"\"");
        } else {
            out.push(c);
        }
    }
    out.push('"');
    out
}

fn run_sqlite(ctx: &mut StageCtx, spec: SqliteSpec) {
    if ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("SQLITE must be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("SQLITE: only the primary input may be connected");
            return;
        }
    }
    if !ctx.output_connected(StreamId::PRIMARY) {
        return;
    }

    let sql = match &spec.source {
        SqliteSource::Table(table) => format!("SELECT * FROM {}", quote_ident(table)),
        SqliteSource::Sql(sql) => sql.clone(),
    };

    let conn = match Connection::open_with_flags(Path::new(&spec.path), READ_FLAGS) {
        Ok(c) => c,
        Err(e) => {
            ctx.fail(format!("file read {}: {e}", spec.path));
            return;
        }
    };

    let mut stmt = match conn.prepare(&sql) {
        Ok(s) => s,
        Err(e) => {
            ctx.fail(format!("SQLITE: {e}"));
            return;
        }
    };

    let col_count = stmt.column_count();
    let col_names: Vec<String> = (0..col_count)
        .map(|i| stmt.column_name(i).unwrap_or("").to_string())
        .collect();

    ctx.select_output(StreamId::PRIMARY);
    let mut rows = match stmt.query([]) {
        Ok(r) => r,
        Err(e) => {
            ctx.fail(format!("SQLITE: {e}"));
            return;
        }
    };
    loop {
        let row = match rows.next() {
            Ok(Some(r)) => r,
            Ok(None) => break,
            Err(e) => {
                ctx.fail(format!("SQLITE: {e}"));
                return;
            }
        };
        let mut map = Map::new();
        for (i, name) in col_names.iter().enumerate() {
            let value = match row.get_ref(i) {
                Ok(v) => sqlite_to_json(v),
                Err(e) => {
                    ctx.fail(format!("SQLITE: {e}"));
                    return;
                }
            };
            map.insert(name.clone(), value);
        }
        let rec = match record_from_json_object(Value::Object(map)) {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("SQLITE: {e}"));
                return;
            }
        };
        if ctx.write(rec).is_err() {
            return;
        }
    }
}

pub(crate) fn sqlite_to_json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::Number(i.into()),
        ValueRef::Real(f) => {
            if f.is_finite() {
                Number::from_f64(f)
                    .map(Value::Number)
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        ValueRef::Text(bytes) => Value::String(String::from_utf8_lossy(bytes).into_owned()),
        ValueRef::Blob(bytes) => Value::String(encode_base64(bytes)),
    }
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

    #[test]
    fn parse_path_and_table() {
        let spec = parse_sqlite(&["orders.db".into(), "orders".into()]).unwrap();
        assert_eq!(spec.path, "orders.db");
        match spec.source {
            SqliteSource::Table(t) => assert_eq!(t, "orders"),
            SqliteSource::Sql(_) => panic!("bare table should not parse as SQL"),
        }
        assert!(parse_sqlite(&[]).unwrap_err().contains("path is required"));
        assert!(parse_sqlite(&["orders.db".into()])
            .unwrap_err()
            .contains("table name or SQL query"));
        assert!(
            parse_sqlite(&["orders.db".into(), "orders".into(), "extra".into()])
                .unwrap_err()
                .contains("unrecognized")
        );
    }

    #[test]
    fn parse_delimited_sql() {
        let spec = parse_sqlite(&[
            "orders.db".into(),
            "/SELECT customer FROM orders WHERE region = 'East'/".into(),
        ])
        .unwrap();
        match spec.source {
            SqliteSource::Sql(sql) => {
                assert_eq!(sql, "SELECT customer FROM orders WHERE region = 'East'");
            }
            SqliteSource::Table(_) => panic!("delimited SQL should not parse as a table"),
        }
        let spec = parse_sqlite(&[
            "orders.db".into(),
            "#SELECT region, SUM(amount) AS total FROM orders GROUP BY region#".into(),
        ])
        .unwrap();
        match spec.source {
            SqliteSource::Sql(sql) => assert!(sql.contains("SUM(amount)")),
            SqliteSource::Table(_) => panic!("# delimited SQL should parse"),
        }
        assert!(parse_sqlite(&["orders.db".into(), "//".into()])
            .unwrap_err()
            .contains("empty"));
    }

    #[test]
    fn write_is_not_a_reader() {
        match parse_sqlite_op(&["write".into(), "out.db".into(), "orders".into()]).unwrap() {
            SqliteOp::Write(w) => {
                assert_eq!(w.path, "out.db");
                assert_eq!(w.table, "orders");
                assert!(!w.replace);
            }
            SqliteOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
        match parse_sqlite_op(&[
            "WRITE".into(),
            "out.db".into(),
            "orders".into(),
            "replace".into(),
        ])
        .unwrap()
        {
            SqliteOp::Write(w) => assert!(w.replace),
            SqliteOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
    }

    #[test]
    fn quote_ident_doubles_interior_quotes() {
        assert_eq!(quote_ident("orders"), "\"orders\"");
        assert_eq!(quote_ident("from"), "\"from\"");
        assert_eq!(quote_ident("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn base64_padding() {
        assert_eq!(encode_base64(b"Man"), "TWFu");
        assert_eq!(encode_base64(b"a"), "YQ==");
        assert_eq!(encode_base64(b"ab"), "YWI=");
    }
}
