//! GSHEETS — portable stage. Reads or writes a Google spreadsheet as JSON
//! object records.
//!
//! Reader: `gsheets <url-or-id> [SHEET <sheet>] [RANGE <A1:Z99>] [NOHEADERS]
//! [TOKEN ENV <var>] [KEYFILE <path>]`. Must be first. With no credentials,
//! a public sheet is read through Google's CSV export. With a bearer token
//! or a service account JSON key, the Sheets API v4 is used.
//!
//! Writer: `gsheets write <url-or-id> [SHEET <sheet>] [RANGE <A1:Z99>]
//! [APPEND|REPLACE] [TOKEN ENV <var>] [KEYFILE <path>]`. Must not be first.
//! Credentials are required. REPLACE is the default. Copies records through
//! when the primary output is connected.

use std::collections::HashSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pipe_core::{StageCtx, StreamId};
use pipe_net::{
    Client, Header, HeaderValue, HttpRequest, HttpResponse, Job, JobResult, Method, Redactor,
    Secret, Worker,
};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::{Pkcs1v15Sign, RsaPrivateKey};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::json_row::{csv_detect_number, record_from_json_object};

const DEFAULT_EXPORT_BASE: &str = "https://docs.google.com";
const DEFAULT_API_BASE: &str = "https://sheets.googleapis.com";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const SHEETS_SCOPE: &str = "https://www.googleapis.com/auth/spreadsheets";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);

const ENV_TOKEN: &str = "GOOGLE_SHEETS_TOKEN";
const ENV_KEYFILE: &str = "GOOGLE_APPLICATION_CREDENTIALS";
const ENV_EXPORT_BASE: &str = "PIPE_GSHEETS_EXPORT_BASE";
const ENV_API_BASE: &str = "PIPE_GSHEETS_API_BASE";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetTarget {
    pub id: String,
    pub gid: Option<String>,
    pub origin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GsheetsAuth {
    TokenEnv(String),
    KeyFile(String),
}

#[derive(Clone, Debug)]
pub struct GsheetsSpec {
    pub target: SheetTarget,
    pub sheet: Option<String>,
    pub range: Option<String>,
    pub noheaders: bool,
    pub auth: Option<GsheetsAuth>,
}

pub enum GsheetsOp {
    Read(GsheetsSpec),
    Write(crate::gsheets_write::GsheetsWriteSpec),
}

pub fn gsheets(args: Vec<String>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| match parse_gsheets_op(&args) {
        Ok(GsheetsOp::Read(spec)) => run_gsheets(ctx, spec),
        Ok(GsheetsOp::Write(spec)) => crate::gsheets_write::run_gsheets_write(ctx, spec),
        Err(e) => ctx.fail(format!("GSHEETS: {e}")),
    })
}

pub fn check_gsheets(args: &[String]) -> Result<(), String> {
    parse_gsheets_op(args).map(|_| ())
}

pub fn parse_gsheets_op(args: &[String]) -> Result<GsheetsOp, String> {
    if args
        .first()
        .is_some_and(|s| s.eq_ignore_ascii_case("WRITE"))
    {
        crate::gsheets_write::parse_write(&args[1..]).map(GsheetsOp::Write)
    } else {
        parse_gsheets(args).map(GsheetsOp::Read)
    }
}

pub fn parse_gsheets(args: &[String]) -> Result<GsheetsSpec, String> {
    if args.is_empty() || args[0].is_empty() {
        return Err("spreadsheet URL or ID is required".into());
    }
    let target = parse_target(&args[0])?;
    let mut sheet = None;
    let mut range = None;
    let mut noheaders = false;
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
        } else if u == "NOHEADERS" {
            if noheaders {
                return Err("NOHEADERS was already specified".into());
            }
            noheaders = true;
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
    Ok(GsheetsSpec {
        target,
        sheet,
        range,
        noheaders,
        auth,
    })
}

pub fn parse_target(s: &str) -> Result<SheetTarget, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("spreadsheet URL or ID is required".into());
    }
    if let Some(idx) = find_spreadsheets_d(s) {
        let rest = &s[idx + "/spreadsheets/d/".len()..];
        let id = rest.split(['/', '?', '#']).next().unwrap_or("").trim();
        if id.is_empty() {
            return Err("spreadsheet URL is missing the spreadsheet ID".into());
        }
        return Ok(SheetTarget {
            id: id.to_string(),
            gid: extract_gid(s),
            origin: url_origin(s),
        });
    }
    if s.contains('/') || s.contains(' ') || s.contains('?') || s.contains('#') {
        return Err("not a spreadsheet URL or ID".into());
    }
    Ok(SheetTarget {
        id: s.to_string(),
        gid: None,
        origin: None,
    })
}

fn find_spreadsheets_d(s: &str) -> Option<usize> {
    s.find("/spreadsheets/d/")
}

fn extract_gid(s: &str) -> Option<String> {
    for part in s.split(['?', '#', '&']) {
        if let Some(v) = part.strip_prefix("gid=") {
            let v = v.split('&').next().unwrap_or(v).trim();
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn url_origin(s: &str) -> Option<String> {
    let (scheme, rest) = s.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let hostport = rest.split('/').next().unwrap_or("").trim();
    if hostport.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{hostport}"))
}

fn is_google_origin(origin: &str) -> bool {
    let host = origin
        .split("://")
        .nth(1)
        .unwrap_or(origin)
        .split(':')
        .next()
        .unwrap_or(origin)
        .to_ascii_lowercase();
    host == "docs.google.com"
        || host == "www.docs.google.com"
        || host == "sheets.googleapis.com"
        || host == "oauth2.googleapis.com"
        || host.ends_with(".google.com")
}

pub(crate) fn export_base(origin: Option<&str>) -> String {
    if let Ok(v) = std::env::var(ENV_EXPORT_BASE) {
        let v = v.trim().trim_end_matches('/').to_string();
        if !v.is_empty() {
            return v;
        }
    }
    if let Some(o) = origin {
        if !is_google_origin(o) {
            return o.trim_end_matches('/').to_string();
        }
    }
    DEFAULT_EXPORT_BASE.to_string()
}

pub(crate) fn api_base(origin: Option<&str>) -> String {
    if let Ok(v) = std::env::var(ENV_API_BASE) {
        let v = v.trim().trim_end_matches('/').to_string();
        if !v.is_empty() {
            return v;
        }
    }
    if let Some(o) = origin {
        if !is_google_origin(o) {
            return o.trim_end_matches('/').to_string();
        }
    }
    DEFAULT_API_BASE.to_string()
}

const EXCEL_MAX_COL: u32 = 16_384;
const EXCEL_MAX_ROW: u32 = 1_048_576;

pub(crate) fn check_a1_range(s: &str) -> Result<(), String> {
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
    Ok(())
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
    let col = a1_col(&s[..i])?;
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

fn a1_col(s: &str) -> Result<u32, String> {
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

fn run_gsheets(ctx: &mut StageCtx, spec: GsheetsSpec) {
    if ctx.input_connected(StreamId::PRIMARY) {
        ctx.fail("GSHEETS must be a first stage");
        return;
    }
    for stream in ctx.connected_inputs() {
        if stream != StreamId::PRIMARY {
            ctx.fail("GSHEETS: only the primary input may be connected");
            return;
        }
    }
    if !ctx.output_connected(StreamId::PRIMARY) {
        return;
    }

    let creds = match resolve_credentials(ctx, spec.auth.as_ref(), spec.target.origin.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            ctx.fail(format!("GSHEETS: {e}"));
            return;
        }
    };

    ctx.select_output(StreamId::PRIMARY);
    let rows = if creds.is_some() {
        match read_api(ctx, &spec, creds.as_ref()) {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("GSHEETS: {e}"));
                return;
            }
        }
    } else {
        match read_public_csv(ctx, &spec) {
            Ok(r) => r,
            Err(e) => {
                ctx.fail(format!("GSHEETS: {e}"));
                return;
            }
        }
    };

    for rec in rows {
        if ctx.write(rec).is_err() {
            return;
        }
    }
}

pub(crate) struct Credentials {
    pub authorization: String,
    pub redactor: Redactor,
}

pub(crate) fn resolve_credentials(
    ctx: &mut StageCtx,
    explicit: Option<&GsheetsAuth>,
    origin: Option<&str>,
) -> Result<Option<Credentials>, String> {
    match explicit {
        Some(GsheetsAuth::TokenEnv(var)) => {
            let secret = Secret::from_env(var.clone());
            let value = secret.get()?;
            Ok(Some(bearer_creds(value)))
        }
        Some(GsheetsAuth::KeyFile(path)) => {
            let token = service_account_token(ctx, path, origin)?;
            Ok(Some(bearer_creds(token)))
        }
        None => {
            if let Ok(value) = std::env::var(ENV_TOKEN) {
                if !value.is_empty() {
                    return Ok(Some(bearer_creds(value)));
                }
            }
            if let Ok(path) = std::env::var(ENV_KEYFILE) {
                if !path.is_empty() {
                    let token = service_account_token(ctx, &path, origin)?;
                    return Ok(Some(bearer_creds(token)));
                }
            }
            Ok(None)
        }
    }
}

fn bearer_creds(token: String) -> Credentials {
    let mut redactor = Redactor::new();
    redactor.add(&token);
    let authorization = if token.len() >= 7 && token[..7].eq_ignore_ascii_case("bearer ") {
        token
    } else {
        format!("Bearer {token}")
    };
    redactor.add(&authorization);
    Credentials {
        authorization,
        redactor,
    }
}

pub(crate) fn credentials_help() -> &'static str {
    "GSHEETS WRITE needs TOKEN ENV or KEYFILE (or set GOOGLE_SHEETS_TOKEN or GOOGLE_APPLICATION_CREDENTIALS)"
}

fn service_account_token(
    ctx: &mut StageCtx,
    path: &str,
    origin: Option<&str>,
) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("file read {path}: {e}"))?;
    let key = parse_service_account(&text)?;
    let jwt = sign_service_account_jwt(&key)?;
    let mut redactor = Redactor::new();
    redactor.add(&jwt);
    let token_uri = override_token_uri(&key.token_uri, origin);
    let body = format!(
        "grant_type={}&assertion={}",
        encode_query("urn:ietf:params:oauth:grant-type:jwt-bearer"),
        encode_query(&jwt)
    );
    let req = HttpRequest {
        method: Method::Post,
        url: token_uri,
        headers: vec![Header {
            name: "Content-Type".into(),
            value: HeaderValue::Literal("application/x-www-form-urlencoded".into()),
        }],
        body: body.into_bytes(),
    };
    let resp = http_send(ctx, req, &redactor)?;
    if !(200..300).contains(&resp.status) {
        return Err(redactor.redact(&google_error(resp.status, &resp.body)));
    }
    let json: Value = serde_json::from_slice(&resp.body)
        .map_err(|_| "token endpoint did not return JSON".to_string())?;
    json.get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .ok_or_else(|| "token endpoint did not return an access_token".to_string())
}

fn override_token_uri(token_uri: &str, origin: Option<&str>) -> String {
    if let Some(o) = origin {
        if !is_google_origin(o) {
            if let Some(path) = token_uri
                .split("://")
                .nth(1)
                .and_then(|r| r.find('/').map(|i| &r[i..]))
            {
                return format!("{}{path}", o.trim_end_matches('/'));
            }
            return format!("{}/token", o.trim_end_matches('/'));
        }
    }
    token_uri.to_string()
}

pub(crate) struct ServiceAccountKey {
    pub client_email: String,
    pub private_key: String,
    pub token_uri: String,
}

pub(crate) fn parse_service_account(text: &str) -> Result<ServiceAccountKey, String> {
    let v: Value = serde_json::from_str(text)
        .map_err(|_| "KEYFILE is not a Google service account JSON key".to_string())?;
    let client_email = v
        .get("client_email")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("KEYFILE is missing client_email")?
        .to_string();
    let private_key = v
        .get("private_key")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("KEYFILE is missing private_key")?
        .to_string();
    let token_uri = v
        .get("token_uri")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TOKEN_URI)
        .to_string();
    Ok(ServiceAccountKey {
        client_email,
        private_key,
        token_uri,
    })
}

pub(crate) fn sign_service_account_jwt(key: &ServiceAccountKey) -> Result<String, String> {
    let now = unix_now();
    let mut claims = Map::new();
    claims.insert("iss".into(), Value::String(key.client_email.clone()));
    claims.insert("sub".into(), Value::String(key.client_email.clone()));
    claims.insert("aud".into(), Value::String(key.token_uri.clone()));
    claims.insert("iat".into(), Value::Number(now.into()));
    claims.insert("exp".into(), Value::Number((now + 3600).into()));
    claims.insert("scope".into(), Value::String(SHEETS_SCOPE.into()));
    let header = r#"{"alg":"RS256","typ":"JWT"}"#;
    let payload = serde_json::to_string(&Value::Object(claims))
        .map_err(|_| "cannot build the service account token request".to_string())?;
    let signing_input = format!(
        "{}.{}",
        b64url(header.as_bytes()),
        b64url(payload.as_bytes())
    );
    let rsa_key = load_rsa_pem(&key.private_key)?;
    let hashed = Sha256::digest(signing_input.as_bytes());
    let sig = rsa_key
        .sign(Pkcs1v15Sign::new::<Sha256>(), &hashed)
        .map_err(|_| "cannot sign the service account token request".to_string())?;
    Ok(format!("{}.{}", signing_input, b64url(&sig)))
}

fn load_rsa_pem(pem: &str) -> Result<RsaPrivateKey, String> {
    let pem = pem.replace("\\n", "\n");
    if let Ok(k) = RsaPrivateKey::from_pkcs8_pem(&pem) {
        return Ok(k);
    }
    RsaPrivateKey::from_pkcs1_pem(&pem)
        .map_err(|_| "KEYFILE private_key is not a valid RSA PEM".to_string())
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn b64url(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        let n = (u32::from(data[i]) << 16) | (u32::from(data[i + 1]) << 8) | u32::from(data[i + 2]);
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(T[((n >> 6) & 63) as usize] as char);
        out.push(T[(n & 63) as usize] as char);
        i += 3;
    }
    match data.len() - i {
        1 => {
            let n = u32::from(data[i]) << 16;
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
        }
        2 => {
            let n = (u32::from(data[i]) << 16) | (u32::from(data[i + 1]) << 8);
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push(T[((n >> 6) & 63) as usize] as char);
        }
        _ => {}
    }
    out
}

pub(crate) fn encode_query(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub(crate) fn quote_sheet(name: &str) -> String {
    if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !name.is_empty() {
        name.to_string()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

pub(crate) fn api_range(sheet: Option<&str>, range: Option<&str>) -> String {
    match (sheet, range) {
        (Some(s), Some(r)) => format!("{}!{r}", quote_sheet(s)),
        (Some(s), None) => quote_sheet(s),
        (None, Some(r)) => r.to_string(),
        (None, None) => "A:ZZZ".into(),
    }
}

pub(crate) fn google_error(status: u16, body: &[u8]) -> String {
    if let Ok(v) = serde_json::from_slice::<Value>(body) {
        if let Some(msg) = v.pointer("/error/message").and_then(|m| m.as_str()) {
            let msg = msg.trim();
            if !msg.is_empty() {
                return format!("Google Sheets returned {status}: {msg}");
            }
        }
    }
    match status {
        401 => "Google Sheets returned 401 (credentials were rejected)".into(),
        403 => "Google Sheets returned 403 (access denied)".into(),
        404 => "Google Sheets returned 404 (spreadsheet or range not found)".into(),
        _ => format!("Google Sheets returned {status}"),
    }
}

pub(crate) fn http_send(
    ctx: &mut StageCtx,
    req: HttpRequest,
    redactor: &Redactor,
) -> Result<HttpResponse, String> {
    let client = Client::new(HTTP_TIMEOUT);
    let worker = Worker::start(client, 1, 0);
    if worker
        .submit(Job {
            seq: 0,
            request: req,
        })
        .is_err()
    {
        worker.cancel();
        return Err("worker closed".into());
    }
    loop {
        if let Some(JobResult { result, .. }) = worker.try_recv() {
            worker.cancel();
            return match result {
                Ok((resp, _)) => Ok(resp),
                Err(e) => Err(redactor.redact(&e.message)),
            };
        }
        let deadline = Instant::now() + Duration::from_millis(1);
        if ctx.wait_until(deadline).is_err() {
            worker.cancel();
            return Err("cancelled".into());
        }
    }
}

pub(crate) fn auth_headers(creds: &Credentials) -> Vec<Header> {
    vec![Header {
        name: "Authorization".into(),
        value: HeaderValue::Literal(creds.authorization.clone()),
    }]
}

fn public_not_readable() -> String {
    "this spreadsheet is not publicly readable. In Google Sheets, open Share and choose Anyone with the link can view, or supply TOKEN ENV or a KEYFILE service account JSON key".into()
}

fn looks_like_html(resp: &HttpResponse) -> bool {
    if resp.headers.iter().any(|(n, v)| {
        n.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("text/html")
    }) {
        return true;
    }
    let body = String::from_utf8_lossy(&resp.body);
    let t = body.trim_start();
    starts_ignore_ascii(t, "<!doctype html") || starts_ignore_ascii(t, "<html")
}

fn starts_ignore_ascii(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|h| h.eq_ignore_ascii_case(prefix))
}

fn read_public_csv(
    ctx: &mut StageCtx,
    spec: &GsheetsSpec,
) -> Result<Vec<pipe_core::Record>, String> {
    let url = public_csv_url(spec);
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: Vec::new(),
        body: Vec::new(),
    };
    let resp = http_send(ctx, req, &Redactor::new())?;
    if looks_like_html(&resp) {
        return Err(public_not_readable());
    }
    if resp.status == 401 || resp.status == 403 {
        return Err(public_not_readable());
    }
    if !(200..300).contains(&resp.status) {
        return Err(google_error(resp.status, &resp.body));
    }
    let text = String::from_utf8(resp.body).map_err(|_| "CSV export was not UTF-8".to_string())?;
    let trimmed = text.trim_start_matches('\u{feff}');
    if trimmed.trim_start().starts_with('<') {
        return Err(public_not_readable());
    }
    records_from_csv(trimmed, spec.noheaders)
}

pub(crate) fn public_csv_url(spec: &GsheetsSpec) -> String {
    let base = export_base(spec.target.origin.as_deref());
    let id = &spec.target.id;
    let use_gid = spec.sheet.is_none() && spec.target.gid.is_some();
    if use_gid && spec.range.is_none() {
        let gid = spec.target.gid.as_deref().unwrap();
        return format!("{base}/spreadsheets/d/{id}/export?format=csv&gid={gid}");
    }
    let mut url = format!("{base}/spreadsheets/d/{id}/gviz/tq?tqx=out:csv");
    if let Some(sheet) = &spec.sheet {
        url.push_str("&sheet=");
        url.push_str(&encode_query(sheet));
    } else if let Some(gid) = &spec.target.gid {
        url.push_str("&gid=");
        url.push_str(&encode_query(gid));
    }
    if let Some(range) = &spec.range {
        url.push_str("&range=");
        url.push_str(&encode_query(range));
    }
    url
}

fn records_from_csv(text: &str, noheaders: bool) -> Result<Vec<pipe_core::Record>, String> {
    let rows = parse_csv_body(text)?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let header_row = &rows[0];
    let names = header_names_from_text(header_row, noheaders);
    let data = if noheaders { &rows[..] } else { &rows[1..] };
    let mut out = Vec::with_capacity(data.len());
    for row in data {
        let mut map = Map::new();
        for (i, name) in names.iter().enumerate() {
            let cell = row.get(i).map(|s| s.as_str()).unwrap_or("");
            map.insert(name.clone(), csv_cell_to_json(cell));
        }
        out.push(record_from_json_object(Value::Object(map))?);
    }
    Ok(out)
}

fn csv_cell_to_json(cell: &str) -> Value {
    if cell.is_empty() {
        return Value::Null;
    }
    if let Some(n) = csv_detect_number(cell) {
        return Value::Number(n);
    }
    Value::String(cell.to_string())
}

pub(crate) fn header_names_from_text(cells: &[String], noheaders: bool) -> Vec<String> {
    if noheaders {
        return (1..=cells.len()).map(|i| format!("col{i}")).collect();
    }
    let mut used = HashSet::new();
    let mut names = Vec::with_capacity(cells.len());
    for (i, cell) in cells.iter().enumerate() {
        let mut base = cell.trim().to_string();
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

fn parse_csv_body(input: &str) -> Result<Vec<Vec<String>>, String> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    let mut rest = input.to_string();
    if !rest.ends_with('\n') {
        rest.push('\n');
    }
    let mut rows = Vec::new();
    while !rest.is_empty() {
        match take_csv_row(&rest)? {
            Some((row, next)) => {
                rows.push(row);
                rest = next;
            }
            None => return Err("unclosed quoted field in CSV export".into()),
        }
    }
    if rows.last().is_some_and(|r| r.len() == 1 && r[0].is_empty()) {
        rows.pop();
    }
    Ok(rows)
}

fn take_csv_row(input: &str) -> Result<Option<(Vec<String>, String)>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    if chars.is_empty() {
        return Ok(None);
    }
    while i < chars.len() {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
                i += 1;
                continue;
            }
            field.push(c);
            i += 1;
            continue;
        }
        match c {
            '"' => {
                if !field.is_empty() {
                    return Err("quote is only allowed at the start of a field".into());
                }
                in_quotes = true;
                i += 1;
            }
            ',' => {
                fields.push(std::mem::take(&mut field));
                i += 1;
            }
            '\n' => {
                fields.push(std::mem::take(&mut field));
                i += 1;
                let rest: String = chars[i..].iter().collect();
                return Ok(Some((fields, rest)));
            }
            '\r' => {
                fields.push(std::mem::take(&mut field));
                i += 1;
                if chars.get(i) == Some(&'\n') {
                    i += 1;
                }
                let rest: String = chars[i..].iter().collect();
                return Ok(Some((fields, rest)));
            }
            _ => {
                field.push(c);
                i += 1;
            }
        }
    }
    if in_quotes {
        return Ok(None);
    }
    fields.push(field);
    Ok(Some((fields, String::new())))
}

fn read_api(
    ctx: &mut StageCtx,
    spec: &GsheetsSpec,
    creds: Option<&Credentials>,
) -> Result<Vec<pipe_core::Record>, String> {
    let creds = creds.ok_or("internal: API read without credentials")?;
    let sheet = match resolve_sheet_title(ctx, spec, creds)? {
        Some(s) => Some(s),
        None => spec.sheet.clone(),
    };
    let range = api_range(sheet.as_deref(), spec.range.as_deref());
    let base = api_base(spec.target.origin.as_deref());
    let url = format!(
        "{base}/v4/spreadsheets/{}/values/{}?valueRenderOption=UNFORMATTED_VALUE",
        encode_path(&spec.target.id),
        encode_path(&range)
    );
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: auth_headers(creds),
        body: Vec::new(),
    };
    let resp = http_send(ctx, req, &creds.redactor)?;
    if !(200..300).contains(&resp.status) {
        return Err(creds
            .redactor
            .redact(&google_error(resp.status, &resp.body)));
    }
    let json: Value = serde_json::from_slice(&resp.body)
        .map_err(|_| "Sheets API did not return JSON".to_string())?;
    let values = json
        .get("values")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    records_from_api_values(&values, spec.noheaders)
}

fn resolve_sheet_title(
    ctx: &mut StageCtx,
    spec: &GsheetsSpec,
    creds: &Credentials,
) -> Result<Option<String>, String> {
    if spec.sheet.is_some() {
        return Ok(None);
    }
    let Some(gid) = spec.target.gid.as_deref() else {
        return Ok(None);
    };
    let gid: i64 = gid
        .parse()
        .map_err(|_| format!("gid {gid} is not a number"))?;
    let base = api_base(spec.target.origin.as_deref());
    let url = format!(
        "{base}/v4/spreadsheets/{}?fields=sheets.properties(sheetId,title)",
        encode_path(&spec.target.id)
    );
    let req = HttpRequest {
        method: Method::Get,
        url,
        headers: auth_headers(creds),
        body: Vec::new(),
    };
    let resp = http_send(ctx, req, &creds.redactor)?;
    if !(200..300).contains(&resp.status) {
        return Err(creds
            .redactor
            .redact(&google_error(resp.status, &resp.body)));
    }
    let json: Value = serde_json::from_slice(&resp.body)
        .map_err(|_| "Sheets API did not return JSON".to_string())?;
    let sheets = json
        .get("sheets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for sheet in sheets {
        let props = sheet.get("properties").cloned().unwrap_or(Value::Null);
        let id = props.get("sheetId").and_then(|v| v.as_i64());
        if id == Some(gid) {
            if let Some(title) = props.get("title").and_then(|v| v.as_str()) {
                return Ok(Some(title.to_string()));
            }
        }
    }
    Err(format!("sheet gid {gid} not found"))
}

fn records_from_api_values(
    values: &[Value],
    noheaders: bool,
) -> Result<Vec<pipe_core::Record>, String> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let header_cells = row_as_strings(&values[0]);
    let names = header_names_from_text(&header_cells, noheaders);
    let width = names.len();
    let data = if noheaders { values } else { &values[1..] };
    let mut out = Vec::with_capacity(data.len());
    for row in data {
        let cells = row.as_array().cloned().unwrap_or_default();
        let mut map = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = cells.get(i).map(api_cell_to_json).unwrap_or(Value::Null);
            map.insert(name.clone(), value);
        }
        if width == 0 {
            continue;
        }
        out.push(record_from_json_object(Value::Object(map))?);
    }
    Ok(out)
}

fn row_as_strings(row: &Value) -> Vec<String> {
    match row.as_array() {
        Some(cells) => cells
            .iter()
            .map(|c| match c {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect(),
        None => Vec::new(),
    }
}

fn api_cell_to_json(cell: &Value) -> Value {
    match cell {
        Value::Null => Value::Null,
        Value::String(s) if s.is_empty() => Value::Null,
        Value::Number(_) | Value::Bool(_) | Value::String(_) => cell.clone(),
        other => other.clone(),
    }
}

pub(crate) fn json_to_cell(value: &Value) -> Value {
    match value {
        Value::Null => Value::String(String::new()),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => value.clone(),
        Value::Array(_) | Value::Object(_) => {
            Value::String(serde_json::to_string(value).unwrap_or_default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_url_id_and_gid() {
        let t = parse_target("1abc_DEF-012").unwrap();
        assert_eq!(t.id, "1abc_DEF-012");
        assert!(t.gid.is_none());
        assert!(t.origin.is_none());

        let t =
            parse_target("https://docs.google.com/spreadsheets/d/1abcDEF/edit#gid=123456").unwrap();
        assert_eq!(t.id, "1abcDEF");
        assert_eq!(t.gid.as_deref(), Some("123456"));
        assert_eq!(t.origin.as_deref(), Some("https://docs.google.com"));

        let t = parse_target("https://docs.google.com/spreadsheets/d/1abcDEF/edit?gid=99#gid=99")
            .unwrap();
        assert_eq!(t.gid.as_deref(), Some("99"));

        let t = parse_target("http://127.0.0.1:9/spreadsheets/d/localid/edit").unwrap();
        assert_eq!(t.id, "localid");
        assert_eq!(t.origin.as_deref(), Some("http://127.0.0.1:9"));

        assert!(parse_target("").unwrap_err().contains("required"));
        assert!(parse_target("https://example.com/nope")
            .unwrap_err()
            .contains("not a spreadsheet"));
    }

    #[test]
    fn parse_reader_options() {
        let spec = parse_gsheets(&["1abc".into()]).unwrap();
        assert_eq!(spec.target.id, "1abc");
        assert!(spec.sheet.is_none());
        assert!(!spec.noheaders);

        let spec = parse_gsheets(&[
            "1abc".into(),
            "SHEET".into(),
            "west".into(),
            "RANGE".into(),
            "A1:C10".into(),
            "NOHEADERS".into(),
            "TOKEN".into(),
            "ENV".into(),
            "MY_TOKEN".into(),
        ])
        .unwrap();
        assert_eq!(spec.sheet.as_deref(), Some("west"));
        assert_eq!(spec.range.as_deref(), Some("A1:C10"));
        assert!(spec.noheaders);
        assert_eq!(spec.auth, Some(GsheetsAuth::TokenEnv("MY_TOKEN".into())));

        assert!(
            parse_gsheets(&["1abc".into(), "TOKEN".into(), "secret".into()])
                .unwrap_err()
                .contains("TOKEN ENV")
        );
        assert!(
            parse_gsheets(&["1abc".into(), "RANGE".into(), "nope".into()])
                .unwrap_err()
                .contains("invalid RANGE")
        );
        assert!(parse_gsheets(&[]).unwrap_err().contains("required"));
    }

    #[test]
    fn write_is_not_a_reader() {
        match parse_gsheets_op(&["write".into(), "1abc".into()]).unwrap() {
            GsheetsOp::Write(w) => {
                assert_eq!(w.target.id, "1abc");
                assert!(w.replace);
            }
            GsheetsOp::Read(_) => panic!("WRITE should not parse as a reader"),
        }
    }

    #[test]
    fn headers_blank_and_duplicate() {
        let cells = [
            "customer".into(),
            "".into(),
            "customer".into(),
            "qty".into(),
        ];
        assert_eq!(
            header_names_from_text(&cells, false),
            vec!["customer", "col2", "customer_2", "qty"]
        );
        assert_eq!(
            header_names_from_text(&cells, true),
            vec!["col1", "col2", "col3", "col4"]
        );
    }

    #[test]
    fn public_csv_url_uses_gid_export() {
        let spec =
            parse_gsheets(&["https://docs.google.com/spreadsheets/d/1abc/edit#gid=77".into()])
                .unwrap();
        let url = public_csv_url(&spec);
        assert!(url.contains("/export?format=csv&gid=77"), "{url}");
        assert!(!url.contains("gviz"), "{url}");
    }

    #[test]
    fn jwt_round_trip_payload() {
        let pem = TEST_PKCS8;
        let key = ServiceAccountKey {
            client_email: "pipe@test.iam.gserviceaccount.com".into(),
            private_key: pem.into(),
            token_uri: "http://127.0.0.1/token".into(),
        };
        let jwt = sign_service_account_jwt(&key).unwrap();
        let mut parts = jwt.split('.');
        let header = parts.next().unwrap();
        let payload = parts.next().unwrap();
        let sig = parts.next().unwrap();
        assert!(parts.next().is_none());
        let json = String::from_utf8(b64url_decode(payload)).unwrap();
        assert!(json.contains("pipe@test.iam.gserviceaccount.com"), "{json}");
        assert!(json.contains(SHEETS_SCOPE), "{json}");
        assert!(!json.contains("BEGIN PRIVATE"), "{json}");
        let signing_input = format!("{header}.{payload}");
        let rsa_key = load_rsa_pem(pem).unwrap();
        let hashed = Sha256::digest(signing_input.as_bytes());
        rsa_key
            .to_public_key()
            .verify(Pkcs1v15Sign::new::<Sha256>(), &hashed, &b64url_decode(sig))
            .expect("RS256 signature");
    }

    fn b64url_decode(s: &str) -> Vec<u8> {
        let mut t = s.replace('-', "+").replace('_', "/");
        while t.len() % 4 != 0 {
            t.push('=');
        }
        let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let bytes: Vec<u8> = t
            .bytes()
            .map(|c| {
                if c == b'=' {
                    0
                } else {
                    table.iter().position(|&x| x == c).unwrap() as u8
                }
            })
            .collect();
        let mut i = 0;
        while i + 4 <= bytes.len() {
            let n = (u32::from(bytes[i]) << 18)
                | (u32::from(bytes[i + 1]) << 12)
                | (u32::from(bytes[i + 2]) << 6)
                | u32::from(bytes[i + 3]);
            out.push(((n >> 16) & 255) as u8);
            if t.as_bytes()[i + 2] != b'=' {
                out.push(((n >> 8) & 255) as u8);
            }
            if t.as_bytes()[i + 3] != b'=' {
                out.push((n & 255) as u8);
            }
            i += 4;
        }
        out
    }

    pub(crate) const TEST_PKCS8: &str = "-----BEGIN PRIVATE KEY-----
MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCuuf5PK+UGln6A
XyxHiDP7KfgYIluIm1JvBKMcGv7zdtFFPMxKfIw4BuTkl+DGM5H00lXx+QanJ/9H
+LmLzGNYb6/Fn/nMvTJALI2vV4ps+Epvz7n4kMnrAEuMURJ8Wrj43pRIbnmVjBsr
0PDps5OvxjFmdAnLUNs9h2eAvyOeWRj9tKTBipGuSr0Do/OADafcsCoMcuZkSB2P
MdYrPIvjpWPop8BvyQdObm17385ExRxSMben4zCwTJ980kT5LXIAdGEIQfEkBd5p
KvAX49djgY/AH2qn2BPjzSYwv6VbCIBWbkn7EYGzWTVrFcC0BKHeK+AR+0DMViI/
Dz2mlVYbAgMBAAECggEAEzR/Zu1gtZoqGmsbn1sxt3wz+Fcib3//DhPY59hxyIn5
U55sqA1Ljkb3tsaY3sBBXUMXTkr8d7gWP69vmZWkH87a56J/Xwk2skYTZr/9B6A8
8lBHVTJ49zsnkqtAmGmSZkx0yQdXlt/5BpZnPJDP/WSP/n5nqzDegENXVZfsztU2
uiwGcjA8eS2pvu6iGkD+8tib5pbF597EQoXvIE6giqVWEDmHHFL1EetzMsgMpRsj
XGOdA6JsWYU96L9HhxHxwYn44gUfRuRZWw6fbD4Gs2fDgRUPebiFNyZFnAwaheC4
1/fDC9ycyZHZd2B4aO6XJH7n75s2Slf9b+zzyBlrTQKBgQDb3fK/D3RNdaSmx/+2
e+BTByso6BqX42/FfJJdLn1FV8GFHw72XEJeDtKipze6mo8teZhhy7XqaOVbI4bP
QqyB5I6+Mh1pFBytudcJXTtqSLtwKA0ZAj9Pz/HBzNd50Kde09yC1MJGyF0xl0eL
yT1aGIhTr6YY7rsARFUdn6bAPQKBgQDLcO+GMlsdvII7PiIvTXQZQn7iExEx2rcc
cm1gR5Tv5Pid/8EBvAdCmbuhYoQ9NB/rD295iBz/oX1bRXm4jEkBwRs7B4ptTSON
kUfoZ3t9dGKMYdZ8+c4KQndFiBzjfMJx0d6O0SwBpDkM+G4Qwqfco4nEjUsMez5r
0CyD9Xm9NwKBgHJ5aswDdeBmoiWb+A3BDZjtIJGZ107Bwg4mv+X4MI0MFdwDwbyP
aJakTRMW0TM9CdL5fldcwwibON9s7eG3qy2uHIv2d82gBRaGrelYO3kpCT5p+/fL
bb9WW182EfKAqsP6ttL/h29nHu6U/1FOo7znDQPVbjuJAKAw88gKub1ZAoGAOmC/
+uw8RT4wyLs9qAE7zXvNWSZLitjOLrWPOU+RJ3228e/P/KVuF+hxdRAGDmIEvrkB
Lgim+ZvnkudO1Gw9DunQ3JF/YXn/N8J2tfPr9cYN+Wah2977BuqnuyYh1A2a5npo
uObBD/+F93jabKjO7ntnLyW0YXKEKP/lpkAsnOUCgYEAmqaFLAk3aJiRwndrWJHX
sp/nZ/du9Iva8dD+csxESzmvlzTKzHcpk6eCgZ9TSlQn2zaD2Sr2nTQ1S9QGgIXR
5slfUCHXiqlFhTaXy2/1xsmL2YITkROO7HdM/UC3+RDc+up/xGzuK3qOn0CFhVDf
rpQxmcgTM2UoyG7xvY+FOfA=
-----END PRIVATE KEY-----
";
}
