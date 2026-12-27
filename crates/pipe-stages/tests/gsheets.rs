//! GSHEETS reader and writer against an in-process mock server. No real network.

#![cfg(feature = "gsheets")]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pipe_core::{PipelineBuilder, Record, StageCtx};
use pipe_net::mock::{MockResponse, MockServer};
use pipe_parser::parse_pipeline;
use pipe_stages::{run_spec, StageRegistry};
use serde_json::Value;

const TEST_PKCS8: &str = "-----BEGIN PRIVATE KEY-----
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

const CSV_ORDERS: &str =
    "customer,amount,region,qty\nAnn,120,East,3\nBen,80,West,1\nCam,200,East,2\n";
const API_ORDERS: &str = r#"{"values":[["customer","amount","region","qty"],["Ann",120,"East",3],["Ben",80,"West",1],["Cam",200,"East",2]]}"#;
const API_TYPES: &str = r#"{"values":[["ok","n","label","note"],[true,1.5,"Ann",null]]}"#;

fn env_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

struct EnvGuard {
    saved: Vec<(&'static str, Option<String>)>,
}

const GUARDED_ENV: &[&str] = &[
    "GOOGLE_SHEETS_TOKEN",
    "GOOGLE_APPLICATION_CREDENTIALS",
    "PIPE_GSHEETS_EXPORT_BASE",
    "PIPE_GSHEETS_API_BASE",
    "PIPE_GSHEETS_TEST_TOKEN",
];

impl EnvGuard {
    fn clear() -> Self {
        let saved = GUARDED_ENV
            .iter()
            .map(|&k| {
                let v = std::env::var(k).ok();
                std::env::remove_var(k);
                (k, v)
            })
            .collect();
        Self { saved }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in &self.saved {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }
}

fn try_spec_collect(spec: &str) -> Result<Vec<String>, String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut reg = StageRegistry::default();
    reg.register(">>COLLECT", {
        let sink_out = Rc::clone(&collected);
        move |_| pipe_stages::collect_to(Rc::clone(&sink_out))
    });
    let full = format!("{spec} | >>COLLECT");
    let parsed = parse_pipeline(&full).expect("parse");
    pipe_stages::run_parsed(&parsed, &reg).map_err(|e| e.to_string())?;
    let result = collected.borrow().clone();
    Ok(result)
}

fn peer_disconnected(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    e.contains("peer disconnected")
        || e.contains("forcibly closed")
        || e.contains("connection reset")
        || e.contains("connection abort")
        || e.contains("broken pipe")
        || e.contains("os error 32")
        || e.contains("os error 54")
        || e.contains("os error 10054")
        || e.contains("os error 10053")
}

/// CI sometimes drops the in-process mock (macOS: Peer disconnected;
/// Windows: WSAECONNRESET 10054).
fn retry_mock<S, T>(make: impl Fn() -> S, mut body: impl FnMut(&S) -> Result<T, String>) -> T {
    let mut last = String::new();
    for _ in 0..8 {
        let srv = make();
        match body(&srv) {
            Ok(v) => return v,
            Err(e) if peer_disconnected(&e) => last = e,
            Err(e) => panic!("{e}"),
        }
    }
    panic!("{last}");
}

fn expect_err(spec: &str) -> Result<String, String> {
    let err = err_of(spec);
    if peer_disconnected(&err) {
        Err(err)
    } else {
        Ok(err)
    }
}

fn err_of(spec: &str) -> String {
    run_spec(spec).unwrap_err().to_string()
}

fn json_rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn emit_json(records: &[&str]) -> Box<dyn FnOnce(&mut StageCtx)> {
    let records: Vec<String> = records.iter().map(|s| (*s).to_string()).collect();
    Box::new(move |ctx| {
        for rec in records {
            if ctx.write(Record::from(rec)).is_err() {
                break;
            }
        }
    })
}

fn sink(out: Rc<RefCell<Vec<String>>>) -> Box<dyn FnOnce(&mut StageCtx)> {
    Box::new(move |ctx| {
        while let Ok(Some(r)) = ctx.read() {
            out.borrow_mut().push(r.to_string_lossy());
        }
    })
}

fn run_write(records: &[&str], target: &str, extra: &[&str]) -> Result<Vec<String>, String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit_json(records));
    let mut args = vec!["write".to_string(), target.to_string()];
    args.extend(extra.iter().map(|s| (*s).to_string()));
    let stage = b.add_stage(
        "GSHEETS",
        StageRegistry::default()
            .create("GSHEETS", args)
            .expect("GSHEETS"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    b.run().map_err(|e| e.to_string())?;
    let result = collected.borrow().clone();
    Ok(result)
}

fn csv_server() -> MockServer {
    MockServer::spawn(|req, _| {
        let path = req.path.as_str();
        if path.contains("/spreadsheets/d/signin/") {
            return MockResponse::text(200, "<!DOCTYPE html><html><body>Sign in</body></html>")
                .header("Content-Type", "text/html; charset=utf-8");
        }
        if path.contains("/spreadsheets/d/dup/") {
            return MockResponse::text(200, "qty,,qty\n1,2,3\n").header("Content-Type", "text/csv");
        }
        if path.contains("/export") && path.contains("gid=77") {
            return MockResponse::text(200, "customer,amount\nBen,80\n")
                .header("Content-Type", "text/csv");
        }
        if path.contains("/gviz/tq") && path.contains("tqx=out:csv") {
            if path.contains("sheet=west") {
                return MockResponse::text(200, "customer,amount\nBen,80\n")
                    .header("Content-Type", "text/csv");
            }
            if path.contains("range=A1%3AB3") || (path.contains("range=A1") && path.contains("B3"))
            {
                return MockResponse::text(200, "customer,amount\nAnn,120\nBen,80\n")
                    .header("Content-Type", "text/csv");
            }
            if path.contains("gid=77") {
                return MockResponse::text(200, "customer,amount\nBen,80\n")
                    .header("Content-Type", "text/csv");
            }
            return MockResponse::text(200, CSV_ORDERS).header("Content-Type", "text/csv");
        }
        MockResponse::status(404)
    })
}

fn api_server() -> MockServer {
    MockServer::spawn(|req, _| {
        let auth = req
            .headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| v.as_str())
            .unwrap_or("");
        if req.method == "POST" && req.path.starts_with("/token") {
            let body = String::from_utf8_lossy(&req.body);
            if body.contains("grant_type=") && body.contains("assertion=") {
                return MockResponse::json(
                    200,
                    r#"{"access_token":"mock-access","token_type":"Bearer","expires_in":3600}"#,
                );
            }
            return MockResponse::json(400, r#"{"error":"invalid_grant"}"#);
        }
        if !auth.eq_ignore_ascii_case("Bearer mock-access")
            && !auth.eq_ignore_ascii_case("Bearer test-token")
        {
            return MockResponse::json(
                401,
                r#"{"error":{"code":401,"message":"Request had invalid authentication credentials."}}"#,
            );
        }
        let path = req.path.as_str();
        if path.contains("/spreadsheets/missing") {
            return MockResponse::status(404);
        }
        if path.contains("/spreadsheets/forbidden") {
            return MockResponse::json(
                403,
                r#"{"error":{"code":403,"message":"The caller does not have permission"}}"#,
            );
        }
        if req.method == "GET" && path.contains("/values/") && path.contains("west") {
            return MockResponse::json(200, r#"{"values":[["customer","amount"],["Ben",80]]}"#);
        }
        if req.method == "GET" && path.contains("/values/") && path.contains("types") {
            return MockResponse::json(200, API_TYPES);
        }
        if req.method == "GET" && path.contains("fields=sheets.properties") {
            return MockResponse::json(
                200,
                r#"{"sheets":[{"properties":{"sheetId":77,"title":"west"}}]}"#,
            );
        }
        if req.method == "GET" && path.contains("/values/") {
            return MockResponse::json(200, API_ORDERS);
        }
        if req.method == "POST" && path.contains(":clear") {
            return MockResponse::json(
                200,
                r#"{"spreadsheetId":"sheetid","clearedRange":"A:ZZZ"}"#,
            );
        }
        if req.method == "PUT" && path.contains("/values/") {
            return MockResponse::json(200, r#"{"updatedRows":2}"#);
        }
        if req.method == "POST" && path.contains(":append") {
            return MockResponse::json(200, r#"{"updates":{"updatedRows":1}}"#);
        }
        MockResponse::status(404)
    })
}

fn target(srv: &MockServer, id: &str) -> String {
    format!(
        "{}/spreadsheets/d/{id}/edit",
        srv.url("").trim_end_matches('/')
    )
}

fn target_gid(srv: &MockServer, id: &str, gid: &str) -> String {
    format!(
        "{}/spreadsheets/d/{id}/edit#gid={gid}",
        srv.url("").trim_end_matches('/'),
    )
}

fn set_api_base(srv: &MockServer) {
    std::env::set_var("PIPE_GSHEETS_API_BASE", srv.url("").trim_end_matches('/'));
}

fn header_of<'a>(req: &'a pipe_net::mock::CapturedRequest, name: &str) -> Option<&'a str> {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

#[test]
fn registry_has_gsheets() {
    let reg = StageRegistry::default();
    assert!(reg.contains("GSHEETS"));
    assert!(reg.contains("gsheets"));
}

#[test]
fn public_csv_orders() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let url = target(srv, "sheetid");
        let out = try_spec_collect(&format!(
            "gsheets {url} | spec $customer 1 / / next $amount next"
        ))?;
        assert_eq!(out, vec!["Ann 120", "Ben 80", "Cam 200"]);
        Ok(())
    });
}

#[test]
fn public_csv_sheet_range_noheaders() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let url = target(srv, "sheetid");
        let west = try_spec_collect(&format!("gsheets {url} SHEET west | spec $customer 1"))?;
        assert_eq!(west, vec!["Ben"]);
        let ranged = try_spec_collect(&format!(
            "gsheets {url} RANGE A1:B3 | spec $customer 1 / / next $amount next"
        ))?;
        assert_eq!(ranged, vec!["Ann 120", "Ben 80"]);
        let headless = try_spec_collect(&format!(
            "gsheets {url} RANGE A1:B3 NOHEADERS | spec $col1 1"
        ))?;
        assert_eq!(headless[0], "customer");
        Ok(())
    });
}

#[test]
fn public_csv_gid_export() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let url = target_gid(srv, "sheetid", "77");
        let out = try_spec_collect(&format!("gsheets {url} | spec $customer 1"))?;
        assert_eq!(out, vec!["Ben"]);
        let log = srv.log();
        assert!(
            log.iter()
                .any(|r| r.path.contains("/export") && r.path.contains("gid=77")),
            "{:?}",
            log.iter().map(|r| r.path.clone()).collect::<Vec<_>>()
        );
        Ok(())
    });
}

#[test]
fn public_html_signin_is_a_clear_error() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let url = target(srv, "signin");
        let err = expect_err(&format!("gsheets {url} | hole"))?;
        assert!(
            err.to_ascii_lowercase().contains("publicly readable"),
            "{err}"
        );
        assert!(err.contains("Anyone with the link"), "{err}");
        Ok(())
    });
}

#[test]
fn blank_and_duplicate_headers() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let url = target(srv, "dup");
        let out = try_spec_collect(&format!("gsheets {url}"))?;
        let rows = json_rows(&out);
        assert_eq!(rows[0]["qty"], 1);
        assert_eq!(rows[0]["col2"], 2);
        assert_eq!(rows[0]["qty_2"], 3);
        Ok(())
    });
}

#[test]
fn authenticated_api_read_types() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "types");
        let out = try_spec_collect(&format!(
            "gsheets {url} SHEET types TOKEN ENV PIPE_GSHEETS_TEST_TOKEN"
        ))?;
        let rows = json_rows(&out);
        assert_eq!(rows[0]["ok"], true);
        assert_eq!(rows[0]["n"].as_f64(), Some(1.5));
        assert_eq!(rows[0]["label"], "Ann");
        assert_eq!(rows[0]["note"], Value::Null);
        Ok(())
    });
}

#[test]
fn authenticated_sheet_and_range() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let out = try_spec_collect(&format!(
            "gsheets {url} SHEET west TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | spec $customer 1"
        ))?;
        assert_eq!(out, vec!["Ben"]);
        Ok(())
    });
}

#[test]
fn public_csv_bare_id_uses_export_base() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    retry_mock(csv_server, |srv| {
        let base = srv.url("").trim_end_matches('/').to_string();
        std::env::set_var("PIPE_GSHEETS_EXPORT_BASE", &base);
        try_spec_collect("gsheets sheetid | spec $customer 1").map(|out| {
            assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
        })
    });
}

#[test]
fn authenticated_range_and_noheaders() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let ranged = try_spec_collect(&format!(
            "gsheets {url} RANGE A1:B3 TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | spec $customer 1"
        ))?;
        assert_eq!(ranged, vec!["Ann", "Ben", "Cam"]);
        let log = srv.log();
        assert!(
            log.iter()
                .any(|r| r.path.contains("A1") && r.path.contains("B3")),
            "{:?}",
            log.iter().map(|r| r.path.clone()).collect::<Vec<_>>()
        );
        let headless = try_spec_collect(&format!(
            "gsheets {url} NOHEADERS TOKEN ENV PIPE_GSHEETS_TEST_TOKEN"
        ))?;
        let rows = json_rows(&headless);
        assert_eq!(rows[0]["col1"], "customer");
        Ok(())
    });
}

#[test]
fn write_replace_and_passthrough() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let copied = run_write(
            &[
                r#"{"customer":"Ann","amount":120}"#,
                r#"{"customer":"Ben","region":"West","amount":80}"#,
            ],
            &url,
            &["TOKEN", "ENV", "PIPE_GSHEETS_TEST_TOKEN"],
        )?;
        assert_eq!(copied.len(), 2);
        let log = srv.log();
        assert!(log
            .iter()
            .any(|r| r.method == "POST" && r.path.contains(":clear")));
        let put = log.iter().find(|r| r.method == "PUT").expect("PUT values");
        let body: Value = serde_json::from_slice(&put.body).unwrap();
        let values = body["values"].as_array().unwrap();
        assert_eq!(values[0], json_array(&["customer", "amount", "region"]));
        assert_eq!(values[1][0], "Ann");
        assert_eq!(values[1][1], 120);
        assert_eq!(values[2][2], "West");
        Ok(())
    });
}

fn json_array(cols: &[&str]) -> Value {
    Value::Array(cols.iter().map(|s| Value::String((*s).into())).collect())
}

#[test]
fn write_append_mixed_and_nested() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        run_write(
            &[r#"{"ok":true,"books":[{"title":"Dune","copies":3}],"note":null}"#],
            &url,
            &["APPEND", "TOKEN", "ENV", "PIPE_GSHEETS_TEST_TOKEN"],
        )?;
        let log = srv.log();
        assert!(log
            .iter()
            .any(|r| r.method == "GET" && r.path.contains("/values/")));
        let append = log
            .iter()
            .find(|r| r.method == "POST" && r.path.contains(":append"))
            .expect("append");
        assert!(append.path.contains("valueInputOption=RAW"));
        assert!(append.path.contains("insertDataOption=INSERT_ROWS"));
        let body: Value = serde_json::from_slice(&append.body).unwrap();
        let row = &body["values"][0];
        assert_eq!(row[0], true);
        assert_eq!(row[1], r#"[{"title":"Dune","copies":3}]"#);
        assert_eq!(row[2], "");
        Ok(())
    });
}

#[test]
fn write_empty_input_clears_on_replace() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        run_write(&[], &url, &["TOKEN", "ENV", "PIPE_GSHEETS_TEST_TOKEN"])?;
        let log = srv.log();
        assert!(log.iter().any(|r| r.path.contains(":clear")));
        assert!(!log.iter().any(|r| r.method == "PUT"));
        Ok(())
    });
}

#[test]
fn write_missing_credentials() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    let err = err_of("literal {\"customer\":\"Ann\"} | gsheets write 1abc | hole");
    assert!(
        err.contains("TOKEN ENV") || err.contains("KEYFILE") || err.contains("GOOGLE_SHEETS_TOKEN"),
        "{err}"
    );
}

#[test]
fn service_account_jwt_token_exchange() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    let n = AtomicUsize::new(0);
    retry_mock(api_server, |srv| {
        let path = std::env::temp_dir().join(format!(
            "portable-pipelines-gsheets-key-{}-{}.json",
            std::process::id(),
            n.fetch_add(1, Ordering::SeqCst)
        ));
        let token_uri = format!("{}/token", srv.url("").trim_end_matches('/'));
        let key = serde_json::json!({
            "client_email": "pipe@test.iam.gserviceaccount.com",
            "private_key": TEST_PKCS8,
            "token_uri": token_uri,
        });
        std::fs::write(&path, serde_json::to_vec(&key).unwrap()).unwrap();
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let out = match try_spec_collect(&format!(
            "gsheets {url} KEYFILE \"{}\" | spec $customer 1",
            path.display()
        )) {
            Ok(out) => out,
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
        };
        let _ = std::fs::remove_file(&path);
        assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
        let log = srv.log();
        let token_req = log
            .iter()
            .find(|r| r.method == "POST" && r.path.starts_with("/token"))
            .expect("token exchange");
        let body = String::from_utf8_lossy(&token_req.body);
        assert!(body.contains("grant_type="), "{body}");
        assert!(body.contains("assertion="), "{body}");
        assert!(!body.contains("BEGIN PRIVATE"), "{body}");
        let assertion = body
            .split("assertion=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap();
        assert_eq!(assertion.matches('.').count(), 2);
        let payload = assertion.split('.').nth(1).unwrap();
        let json = String::from_utf8(b64url_decode(payload)).unwrap();
        assert!(json.contains("pipe@test.iam.gserviceaccount.com"), "{json}");
        assert!(
            json.contains("https://www.googleapis.com/auth/spreadsheets"),
            "{json}"
        );
        Ok(())
    });
}

fn b64url_decode(s: &str) -> Vec<u8> {
    let mut t = s.replace('-', "+").replace('_', "/");
    while t.len() % 4 != 0 {
        t.push('=');
    }
    let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let chars: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i + 4 <= chars.len() {
        let v = |j: usize| {
            if chars[j] == '=' {
                0u32
            } else {
                table.iter().position(|&x| x == chars[j] as u8).unwrap() as u32
            }
        };
        let n = (v(i) << 18) | (v(i + 1) << 12) | (v(i + 2) << 6) | v(i + 3);
        out.push(((n >> 16) & 255) as u8);
        if chars[i + 2] != '=' {
            out.push(((n >> 8) & 255) as u8);
        }
        if chars[i + 3] != '=' {
            out.push((n & 255) as u8);
        }
        i += 4;
    }
    out
}

#[test]
fn must_be_first() {
    let err = err_of("literal x | gsheets 1abc | hole");
    assert!(err.contains("must be a first stage"), "{err}");
}

#[test]
fn write_must_not_be_first() {
    let err = err_of("gsheets write 1abc | hole");
    assert!(
        err.to_ascii_lowercase().contains("must not be a first"),
        "{err}"
    );
}

#[test]
fn write_rejects_non_object() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let err = expect_err(&format!(
            "literal hello | gsheets write {url} TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | hole"
        ))?;
        assert!(err.contains("not a JSON object"), "{err}");
        Ok(())
    });
}

#[test]
fn api_401_does_not_leak_token() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "super-secret-token-xyz");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "sheetid");
        let err = expect_err(&format!(
            "gsheets {url} TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | hole"
        ))?;
        assert!(err.contains("401"), "{err}");
        assert!(!err.contains("super-secret-token-xyz"), "{err}");
        Ok(())
    });
}

#[test]
fn api_404() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "missing");
        let err = expect_err(&format!(
            "gsheets {url} TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | hole"
        ))?;
        assert!(err.contains("404"), "{err}");
        Ok(())
    });
}

#[test]
fn api_403() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(api_server, |srv| {
        set_api_base(srv);
        let url = target(srv, "forbidden");
        let err = expect_err(&format!(
            "gsheets {url} TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | hole"
        ))?;
        assert!(err.contains("403"), "{err}");
        assert!(!err.contains("test-token"), "{err}");
        Ok(())
    });
}

fn capture_server() -> MockServer {
    MockServer::spawn(|_, _| MockResponse::text(200, "nope"))
}

fn no_credentials_on(srv: &MockServer) {
    for req in srv.log() {
        assert!(
            header_of(&req, "authorization").is_none(),
            "Google credentials must not be sent to the spreadsheet URL host: {:?}",
            req.headers
        );
        let body = String::from_utf8_lossy(&req.body);
        assert!(
            !body.contains("assertion="),
            "service-account assertion must not be sent to the spreadsheet URL host"
        );
        assert!(
            !body.contains("test-token") && !body.contains("Bearer"),
            "token material must not be sent to the spreadsheet URL host: {body}"
        );
    }
}

#[test]
fn token_is_not_sent_to_spreadsheet_url_host() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(
        || (api_server(), capture_server()),
        |pair| {
            let api = &pair.0;
            let evil = &pair.1;
            set_api_base(api);
            let url = target(evil, "sheetid");
            let out = try_spec_collect(&format!(
                "gsheets {url} TOKEN ENV PIPE_GSHEETS_TEST_TOKEN | spec $customer 1"
            ))?;
            assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
            assert!(
                api.log().iter().any(|r| {
                    header_of(r, "authorization")
                        .is_some_and(|v| v.eq_ignore_ascii_case("Bearer test-token"))
                }),
                "token should reach PIPE_GSHEETS_API_BASE"
            );
            no_credentials_on(evil);
            Ok(())
        },
    );
}

#[test]
fn google_sheets_token_env_is_not_sent_to_url_host() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("GOOGLE_SHEETS_TOKEN", "test-token");
    retry_mock(
        || (api_server(), capture_server()),
        |pair| {
            let api = &pair.0;
            let evil = &pair.1;
            set_api_base(api);
            let url = target(evil, "sheetid");
            let out = try_spec_collect(&format!("gsheets {url} | spec $customer 1"))?;
            assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
            no_credentials_on(evil);
            Ok(())
        },
    );
}

#[test]
fn write_token_is_not_sent_to_spreadsheet_url_host() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    std::env::set_var("PIPE_GSHEETS_TEST_TOKEN", "test-token");
    retry_mock(
        || (api_server(), capture_server()),
        |pair| {
            let api = &pair.0;
            let evil = &pair.1;
            set_api_base(api);
            let url = target(evil, "sheetid");
            run_write(
                &[r#"{"customer":"Ann","amount":120}"#],
                &url,
                &["TOKEN", "ENV", "PIPE_GSHEETS_TEST_TOKEN"],
            )?;
            assert!(api
                .log()
                .iter()
                .any(|r| r.method == "POST" && r.path.contains(":clear")));
            no_credentials_on(evil);
            Ok(())
        },
    );
}

#[test]
fn service_account_assertion_is_not_sent_to_spreadsheet_url_host() {
    let _lock = env_lock();
    let _env = EnvGuard::clear();
    let n = AtomicUsize::new(0);
    retry_mock(
        || (api_server(), capture_server()),
        |pair| {
            let api = &pair.0;
            let evil = &pair.1;
            let path = std::env::temp_dir().join(format!(
                "portable-pipelines-gsheets-key-evil-{}-{}.json",
                std::process::id(),
                n.fetch_add(1, Ordering::SeqCst)
            ));
            let token_uri = format!("{}/token", api.url("").trim_end_matches('/'));
            let key = serde_json::json!({
                "client_email": "pipe@test.iam.gserviceaccount.com",
                "private_key": TEST_PKCS8,
                "token_uri": token_uri,
            });
            std::fs::write(&path, serde_json::to_vec(&key).unwrap()).unwrap();
            set_api_base(api);
            let url = target(evil, "sheetid");
            let out = match try_spec_collect(&format!(
                "gsheets {url} KEYFILE \"{}\" | spec $customer 1",
                path.display()
            )) {
                Ok(out) => out,
                Err(e) => {
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
            };
            let _ = std::fs::remove_file(&path);
            assert_eq!(out, vec!["Ann", "Ben", "Cam"]);
            assert!(
                api.log()
                    .iter()
                    .any(|r| r.method == "POST" && r.path.starts_with("/token")),
                "assertion should go to the keyfile token_uri"
            );
            no_credentials_on(evil);
            Ok(())
        },
    );
}
