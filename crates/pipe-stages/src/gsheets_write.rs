//! GSHEETS WRITE — JSON object records become rows in a Google spreadsheet.
//!
//! Syntax: `gsheets write <url-or-id> [SHEET <sheet>] [RANGE <A1:Z99>]
//! [APPEND|REPLACE] [TOKEN ENV <var>] [KEYFILE <path>]`. REPLACE is the
//! default. Credentials are required. Must not be first. Copies each record
//! through when the primary output is connected, like `>`.

use std::collections::HashSet;

use pipe_core::{StageCtx, StreamId};
use pipe_net::{Header, HeaderValue, HttpRequest, Method};
use serde_json::{json, Map, Value};

use crate::gsheets_stage::{
    api_base, api_range, auth_headers, check_a1_range, credentials_help, encode_path, google_error,
    http_send, json_to_cell, parse_target, resolve_credentials, GsheetsAuth, SheetTarget,
};
use crate::json_row::ensure_json_object;

#[derive(Clone, Debug)]
pub struct GsheetsWriteSpec {
    pub target: SheetTarget,
    pub sheet: Option<String>,
    pub range: Option<String>,
    pub replace: bool,
    pub auth: Option<GsheetsAuth>,
}

pub fn parse_write(args: &[String]) -> Result<GsheetsWriteSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("WRITE needs a spreadsheet URL or ID".into());
    }
    let target = parse_target(&args[0])?;
    let mut sheet = None;
    let mut range = None;
    let mut mode = None;
    let mut auth = None;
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
        } else if u == "RANGE" {
            if range.is_some() {
                return Err("RANGE was already specified".into());
            }
            i += 1;
            let s = args
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("RANGE needs an A1:B2 cell range")?;
            check_a1_range(s)?;
            range = Some(s.clone());
            i += 1;
        } else if u == "APPEND" {
            if mode.is_some() {
                return Err("APPEND or REPLACE was already specified".into());
            }
            mode = Some(false);
            i += 1;
        } else if u == "REPLACE" {
            if mode.is_some() {
                return Err("APPEND or REPLACE was already specified".into());
            }
            mode = Some(true);
            i += 1;
        } else if u == "TOKEN" {
            if auth.is_some() {
                return Err("TOKEN or KEYFILE was already specified".into());
            }
            i += 1;
            let next = args.get(i).ok_or("TOKEN requires ENV and a variable")?;
            if !next.eq_ignore_ascii_case("ENV") {
                return Err("a literal token is not allowed; use TOKEN ENV variable".into());
            }
            i += 1;
            let var = args
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("TOKEN ENV requires an environment variable name")?;
            auth = Some(GsheetsAuth::TokenEnv(var.clone()));
            i += 1;
        } else if u == "KEYFILE" {
            if auth.is_some() {
                return Err("TOKEN or KEYFILE was already specified".into());
            }
            i += 1;
            let path = args
                .get(i)
                .filter(|s| !s.is_empty())
                .ok_or("KEYFILE needs a path")?;
            auth = Some(GsheetsAuth::KeyFile(path.clone()));
            i += 1;
        } else {
            return Err(format!("unrecognized operand {}", args[i]));
        }
    }
    Ok(GsheetsWriteSpec {
        target,
        sheet,
        range,
        replace: mode.unwrap_or(true),
        auth,
    })
}

pub fn run_gsheets_write(ctx: &mut StageCtx, spec: GsheetsWriteSpec) {
    if !ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("GSHEETS WRITE must not be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("GSHEETS WRITE: only the primary input may be connected");
            return;
        }
    }
    for stream in ctx.connected_outputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("GSHEETS WRITE has no secondary output");
            return;
        }
    }

    let creds = match resolve_credentials(ctx, spec.auth.as_ref(), spec.target.origin.as_deref()) {
        Ok(Some(c)) => c,
        Ok(None) => {
            ctx.fail(credentials_help().to_string());
            return;
        }
        Err(e) => {
            ctx.fail(format!("GSHEETS WRITE: {e}"));
            return;
        }
    };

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
                ctx.fail(format!("GSHEETS WRITE: {e}"));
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

    if let Err(e) = write_sheet(ctx, &spec, &creds, &columns, &pending) {
        ctx.fail(format!("GSHEETS WRITE: {e}"));
    }
}

fn write_sheet(
    ctx: &mut StageCtx,
    spec: &GsheetsWriteSpec,
    creds: &crate::gsheets_stage::Credentials,
    columns: &[String],
    rows: &[Value],
) -> Result<(), String> {
    let range = api_range(spec.sheet.as_deref(), spec.range.as_deref());
    let base = api_base(spec.target.origin.as_deref());
    let id = encode_path(&spec.target.id);
    let encoded_range = encode_path(&range);

    if spec.replace {
        let clear_url = format!("{base}/v4/spreadsheets/{id}/values/{encoded_range}:clear");
        let req = HttpRequest {
            method: Method::Post,
            url: clear_url,
            headers: json_headers(creds),
            body: b"{}".to_vec(),
        };
        let resp = http_send(ctx, req, &creds.redactor)?;
        if !(200..300).contains(&resp.status) {
            return Err(creds
                .redactor
                .redact(&google_error(resp.status, &resp.body)));
        }
        if columns.is_empty() {
            return Ok(());
        }
        let values = rows_to_values(columns, rows, true);
        put_values(ctx, creds, &base, &id, &encoded_range, &range, values)
    } else {
        if columns.is_empty() {
            return Ok(());
        }
        let empty = range_is_empty(ctx, creds, &base, &id, &encoded_range)?;
        let values = rows_to_values(columns, rows, empty);
        append_values(ctx, creds, &base, &id, &encoded_range, &range, values)
    }
}

fn json_headers(creds: &crate::gsheets_stage::Credentials) -> Vec<Header> {
    let mut headers = auth_headers(creds);
    headers.push(Header {
        name: "Content-Type".into(),
        value: HeaderValue::Literal("application/json".into()),
    });
    headers
}

fn rows_to_values(columns: &[String], rows: &[Value], with_header: bool) -> Vec<Vec<Value>> {
    let mut values = Vec::new();
    if with_header {
        values.push(
            columns
                .iter()
                .map(|c| Value::String(c.clone()))
                .collect::<Vec<_>>(),
        );
    }
    for row in rows {
        let map = row.as_object().cloned().unwrap_or_else(Map::new);
        let cells = columns
            .iter()
            .map(|name| match map.get(name) {
                None | Some(Value::Null) => Value::String(String::new()),
                Some(v) => json_to_cell(v),
            })
            .collect();
        values.push(cells);
    }
    values
}

fn range_is_empty(
    ctx: &mut StageCtx,
    creds: &crate::gsheets_stage::Credentials,
    base: &str,
    id: &str,
    encoded_range: &str,
) -> Result<bool, String> {
    let url = format!("{base}/v4/spreadsheets/{id}/values/{encoded_range}");
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: auth_headers(creds),
        body: Vec::new(),
    };
    let resp = http_send(ctx, req, &creds.redactor)?;
    if resp.status == 404 {
        return Ok(true);
    }
    if !(200..300).contains(&resp.status) {
        return Err(creds
            .redactor
            .redact(&google_error(resp.status, &resp.body)));
    }
    let json: Value = serde_json::from_slice(&resp.body)
        .map_err(|_| "Sheets API did not return JSON".to_string())?;
    let values = json.get("values").and_then(|v| v.as_array());
    Ok(match values {
        None => true,
        Some(rows) => {
            rows.is_empty()
                || rows.iter().all(|row| match row.as_array() {
                    None => true,
                    Some(cells) => cells.iter().all(|c| match c {
                        Value::Null => true,
                        Value::String(s) => s.is_empty(),
                        _ => false,
                    }),
                })
        }
    })
}

fn put_values(
    ctx: &mut StageCtx,
    creds: &crate::gsheets_stage::Credentials,
    base: &str,
    id: &str,
    encoded_range: &str,
    range: &str,
    values: Vec<Vec<Value>>,
) -> Result<(), String> {
    let url = format!("{base}/v4/spreadsheets/{id}/values/{encoded_range}?valueInputOption=RAW");
    let body = json!({
        "range": range,
        "majorDimension": "ROWS",
        "values": values,
    });
    let bytes = serde_json::to_vec(&body).map_err(|e| format!("cannot write JSON ({e})"))?;
    let req = HttpRequest {
        method: Method::Put,
        url,
        headers: json_headers(creds),
        body: bytes,
    };
    let resp = http_send(ctx, req, &creds.redactor)?;
    if !(200..300).contains(&resp.status) {
        return Err(creds
            .redactor
            .redact(&google_error(resp.status, &resp.body)));
    }
    Ok(())
}

fn append_values(
    ctx: &mut StageCtx,
    creds: &crate::gsheets_stage::Credentials,
    base: &str,
    id: &str,
    encoded_range: &str,
    range: &str,
    values: Vec<Vec<Value>>,
) -> Result<(), String> {
    let url = format!(
        "{base}/v4/spreadsheets/{id}/values/{encoded_range}:append?valueInputOption=RAW&insertDataOption=INSERT_ROWS"
    );
    let body = json!({
        "range": range,
        "majorDimension": "ROWS",
        "values": values,
    });
    let bytes = serde_json::to_vec(&body).map_err(|e| format!("cannot write JSON ({e})"))?;
    let req = HttpRequest {
        method: Method::Post,
        url,
        headers: json_headers(creds),
        body: bytes,
    };
    let resp = http_send(ctx, req, &creds.redactor)?;
    if !(200..300).contains(&resp.status) {
        return Err(creds
            .redactor
            .redact(&google_error(resp.status, &resp.body)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_write_defaults_to_replace() {
        let spec = parse_write(&["1abc".into()]).unwrap();
        assert_eq!(spec.target.id, "1abc");
        assert!(spec.replace);
        assert!(spec.sheet.is_none());
        let spec = parse_write(&[
            "1abc".into(),
            "SHEET".into(),
            "orders".into(),
            "APPEND".into(),
        ])
        .unwrap();
        assert!(!spec.replace);
        assert_eq!(spec.sheet.as_deref(), Some("orders"));
        let spec = parse_write(&["1abc".into(), "REPLACE".into()]).unwrap();
        assert!(spec.replace);
        assert!(parse_write(&[]).unwrap_err().contains("URL or ID"));
        assert!(parse_write(&["1abc".into(), "SHEET".into()])
            .unwrap_err()
            .contains("SHEET needs"));
        assert!(parse_write(&["1abc".into(), "SNAPPY".into()])
            .unwrap_err()
            .contains("unrecognized"));
        assert!(
            parse_write(&["1abc".into(), "APPEND".into(), "REPLACE".into()])
                .unwrap_err()
                .contains("already")
        );
    }
}
