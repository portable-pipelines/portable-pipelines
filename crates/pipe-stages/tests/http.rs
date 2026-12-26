//! HTTP stage against an in-process mock server. No real network.

#![cfg(feature = "http")]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use pipe_core::{PipelineBuilder, Record, StageCtx, StreamId};
use pipe_net::mock::{MockResponse, MockServer};
use pipe_parser::parse_pipeline;
use pipe_stages::{run_spec, StageRegistry};
use serde_json::Value;

fn try_spec_collect(spec: &str) -> Result<Vec<String>, String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let sink_out = Rc::clone(&collected);
    let mut reg = StageRegistry::default();
    reg.register(">>COLLECT", {
        let sink_out = Rc::clone(&sink_out);
        move |_| pipe_stages::collect_to(Rc::clone(&sink_out))
    });
    let full = format!("{spec} | >>COLLECT");
    let parsed = parse_pipeline(&full).expect("parse");
    pipe_stages::run_parsed(&parsed, &reg).map_err(|e| e.to_string())?;
    let copied = collected.borrow().clone();
    Ok(copied)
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

fn emit(records: &[&str]) -> Box<dyn FnOnce(&mut StageCtx)> {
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

fn run_http_args(
    records: &[&str],
    args: Vec<String>,
    secondary: bool,
) -> (Vec<String>, Vec<String>) {
    try_run_http_args(records, args, secondary).unwrap()
}

fn try_run_http_args(
    records: &[&str],
    args: Vec<String>,
    secondary: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let reg = StageRegistry::default();
    let primary = Rc::new(RefCell::new(Vec::new()));
    let secondary_out = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let stage = b.add_stage("HTTP", reg.create("HTTP", args).expect("HTTP"));
    let sink_p = b.add_stage("p", sink(Rc::clone(&primary)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    if secondary {
        let sink_s = b.add_stage("s", sink(Rc::clone(&secondary_out)));
        b.connect(stage, StreamId::SECONDARY, sink_s, StreamId::PRIMARY);
    }
    b.run().map_err(|e| e.to_string())?;
    let p = primary.borrow().clone();
    let s = secondary_out.borrow().clone();
    Ok((p, s))
}

fn server() -> MockServer {
    MockServer::spawn(|req, n| match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/json") => MockResponse::json(200, r#"{"city":"Boston","temp":3.1}"#),
        ("GET", "/lines") => MockResponse::text(200, "one\ntwo\nthree\n"),
        ("GET", "/missing") => MockResponse::text(404, "nope"),
        ("GET", "/retry") if n == 1 => MockResponse::status(503),
        ("GET", "/retry") => MockResponse::text(200, "recovered"),
        ("GET", "/wait") if n == 1 => MockResponse::status(429).header("Retry-After", "0"),
        ("GET", "/wait") => MockResponse::text(200, "after-wait"),
        ("GET", "/slow") => MockResponse::text(200, "slow").delayed(Duration::from_millis(120)),
        ("GET", "/fast") => MockResponse::text(200, "fast"),
        ("GET", "/chunk") => MockResponse::chunked(200, b"hello world".to_vec()),
        ("GET", "/go") => MockResponse::redirect("/json"),
        ("GET", "/secret-echo") => {
            let auth = req
                .headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("authorization"))
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            MockResponse::json(200, "{}").header("Authorization", auth)
        }
        ("POST", "/echo") => {
            let body = String::from_utf8_lossy(&req.body).into_owned();
            MockResponse::json(201, format!(r#"{{"got":{body}}}"#))
        }
        ("HEAD", "/json") => MockResponse::status(200),
        ("DELETE", "/item/1") => MockResponse::status(204),
        _ => MockResponse::status(404),
    })
}

#[test]
fn registry_has_http() {
    let reg = StageRegistry::default();
    assert!(reg.contains("HTTP"));
    assert!(reg.contains("http"));
}

#[test]
fn first_stage_get_json() {
    retry_mock(server, |srv| {
        let url = srv.url("/json");
        let out = try_spec_collect(&format!("http get {url} json"))?;
        assert_eq!(out.len(), 1, "{out:?}");
        let v: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(v["city"], "Boston");
        Ok(())
    });
}

#[test]
fn get_each_record_as_url() {
    retry_mock(server, |srv| {
        let json = srv.url("/json");
        let lines = srv.url("/lines");
        let (p, _) = try_run_http_args(&[&json, &lines], vec![], false)?;
        assert!(p[0].contains("Boston"), "{p:?}");
        assert_eq!(p[1], "one\ntwo\nthree\n");
        Ok(())
    });
}

#[test]
fn post_each_record() {
    retry_mock(server, |srv| {
        let url = srv.url("/echo");
        let rec = r#"{"ticket":101}"#;
        let (p, _) = try_run_http_args(&[rec], vec!["post".into(), url], false)?;
        assert!(p[0].contains("101"), "{p:?}");
        Ok(())
    });
}

#[test]
fn json_into_keeps_fields() {
    retry_mock(server, |srv| {
        let url = srv.url("/json");
        let rec = r#"{"city":"Boston","lat":42.36}"#;
        let (p, _) = try_run_http_args(
            &[rec],
            vec![
                "get".into(),
                url,
                "json".into(),
                "into".into(),
                "$weather".into(),
            ],
            false,
        )?;
        let v: Value = serde_json::from_str(&p[0]).unwrap();
        assert_eq!(v["city"], "Boston");
        assert_eq!(v["lat"], 42.36);
        assert_eq!(v["weather"]["temp"], 3.1);
        Ok(())
    });
}

#[test]
fn envelope_redacts_authorization() {
    std::env::set_var("PIPE_HTTP_TOKEN", "s3cret-token");
    retry_mock(server, |srv| {
        let url = srv.url("/secret-echo");
        let out = try_spec_collect(&format!(
            "http get {url} envelope bearer env PIPE_HTTP_TOKEN"
        ))?;
        assert_eq!(out.len(), 1, "{out:?}");
        let joined = out.join("\n");
        assert!(!joined.contains("s3cret-token"), "{joined}");
        let v: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(v["status"], 200);
        assert!(v["ms"].as_u64().is_some());
        assert_eq!(v["headers"]["authorization"], "***");
        Ok(())
    });
    std::env::remove_var("PIPE_HTTP_TOKEN");
}

#[test]
fn lines_splits_body() {
    retry_mock(server, |srv| {
        let url = srv.url("/lines");
        let out = try_spec_collect(&format!("http get {url} lines"))?;
        assert_eq!(out, vec!["one", "two", "three"]);
        Ok(())
    });
}

#[test]
fn ok_404_is_success() {
    retry_mock(server, |srv| {
        let url = srv.url("/missing");
        let out = try_spec_collect(&format!("http get {url} ok 404"))?;
        assert_eq!(out, vec!["nope"]);
        Ok(())
    });
}

#[test]
fn retry_503_then_ok() {
    retry_mock(server, |srv| {
        let url = srv.url("/retry");
        let out = try_spec_collect(&format!("http get {url} retry 2"))?;
        assert_eq!(out, vec!["recovered"]);
        Ok(())
    });
}

#[test]
fn retry_429_retry_after() {
    // macOS CI sometimes drops the mock (Peer disconnected).
    let mut last = String::new();
    for _ in 0..5 {
        let srv = server();
        let url = srv.url("/wait");
        match try_spec_collect(&format!("http get {url} retry 1")) {
            Ok(out) => {
                assert_eq!(out, vec!["after-wait"]);
                return;
            }
            Err(e) if peer_disconnected(&e) => last = e,
            Err(e) => panic!("{e}"),
        }
    }
    panic!("{last}");
}

#[test]
fn timeout_fails_without_secondary() {
    let srv = MockServer::spawn(|req, _| match req.path.as_str() {
        "/slow" => MockResponse::text(200, "late").delayed(Duration::from_secs(3)),
        _ => MockResponse::status(404),
    });
    let url = srv.url("/slow");
    let err = run_spec(&format!("http get {url} timeout 1 | hole"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("timed out") || err.contains("timeout") || err.contains("HTTP"),
        "{err}"
    );
}

#[test]
fn chunked_and_redirect() {
    let mut last = String::new();
    for _ in 0..5 {
        let srv = server();
        match try_spec_collect(&format!("http get {}", srv.url("/chunk"))) {
            Ok(chunk) => {
                assert_eq!(chunk, vec!["hello world"]);
                match try_spec_collect(&format!("http get {} json", srv.url("/go"))) {
                    Ok(bounced) => {
                        let v: Value = serde_json::from_str(&bounced[0]).unwrap();
                        assert_eq!(v["city"], "Boston");
                        return;
                    }
                    Err(e) => last = e,
                }
            }
            Err(e) => last = e,
        }
    }
    panic!("{last}");
}

#[test]
fn parallel_keeps_input_order() {
    retry_mock(server, |srv| {
        let slow = srv.url("/slow");
        let fast = srv.url("/fast");
        let (p, _) =
            try_run_http_args(&[&slow, &fast], vec!["parallel".into(), "2".into()], false)?;
        assert_eq!(p, vec!["slow".to_string(), "fast".to_string()]);
        Ok(())
    });
}

#[test]
fn secondary_gets_failures() {
    // macOS CI sometimes drops the mock on the second request (Peer disconnected).
    let mut last = String::new();
    for _ in 0..3 {
        let srv = server();
        let bad = srv.url("/missing");
        let good = srv.url("/json");
        let (p, s) = run_http_args(&[&bad, &good], vec!["json".into()], true);
        if p.len() == 1 && s.len() == 1 && p[0].contains("Boston") {
            let v: Value = serde_json::from_str(&s[0]).unwrap();
            if v["status"] == 404 && v["error"].as_str().is_some_and(|e| e.contains("404")) {
                return;
            }
        }
        last = format!("primary {p:?} secondary {s:?}");
    }
    panic!("{last}");
}

#[test]
fn failure_without_secondary_fails_the_stage() {
    let srv = server();
    let url = srv.url("/missing");
    let err = run_spec(&format!("literal {url} | http | hole"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("HTTP"), "{err}");
    assert!(err.contains("404"), "{err}");
    assert!(
        err.contains("Issued from stage") || err.contains("Running"),
        "{err}"
    );
}

#[test]
fn literal_secret_rejected() {
    let err = run_spec("http get https://example.com/ header Authorization s3cret-token | hole")
        .unwrap_err()
        .to_string();
    assert!(err.contains("ENV"), "{err}");
    // The HTTP: line must not echo the literal. The dispatcher may still quote
    // the stage source in "Running ...".
    let http_line = err.lines().next().unwrap_or("");
    assert!(http_line.contains("HTTP"), "{err}");
    assert!(!http_line.contains("s3cret-token"), "{err}");
}

#[test]
fn delete_without_write_rejected() {
    let err = run_spec("http delete https://example.com/item/1 | hole")
        .unwrap_err()
        .to_string();
    assert!(err.contains("WRITE"), "{err}");
}

#[test]
fn delete_with_write() {
    retry_mock(server, |srv| {
        let url = srv.url("/item/1");
        let out = try_spec_collect(&format!("http delete {url} write"))?;
        assert_eq!(out, vec![""]);
        Ok(())
    });
}

#[test]
fn limit_caps_requests() {
    retry_mock(
        || {
            let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            let srv = {
                let hits = std::sync::Arc::clone(&hits);
                MockServer::spawn(move |_, _| {
                    hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    MockResponse::text(200, "x")
                })
            };
            (srv, hits)
        },
        |(srv, hits)| {
            let url = srv.url("/x");
            let recs = [url.as_str(), url.as_str(), url.as_str()];
            let (p, _) = try_run_http_args(&recs, vec!["limit".into(), "2".into()], false)?;
            assert_eq!(p.len(), 2, "{p:?}");
            assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
            Ok(())
        },
    );
}

#[test]
fn documented_examples_parse() {
    let specs = [
        r#"< examples\cities.csv | csv | http get https://api.open-meteo.com/v1/forecast?latitude={$lat}&longitude={$lon}&current=temperature_2m json into $weather | spec $city 1 $weather.current.temperature_2m nextword | console"#,
        r#"(end ?) < tickets.jsonl | h: http post https://helpdesk.example.com/api/tickets json bearer env HELPDESK_TOKEN retry 2 | > created.jsonl ? h: | > failed.jsonl"#,
        r#"http get https://example.com/ json"#,
        r#"http delete https://example.com/item/1 write"#,
    ];
    for spec in specs {
        parse_pipeline(spec).unwrap_or_else(|e| panic!("parse {spec:?}: {e}"));
    }
}

#[test]
fn interpolate_field_in_url() {
    let rec = r#"{"city":"Boston"}"#;
    let mut last = String::new();
    for _ in 0..5 {
        let srv = MockServer::spawn(|req, _| {
            if req.path.starts_with("/f/") {
                MockResponse::text(200, &req.path)
            } else {
                MockResponse::status(404)
            }
        });
        let template = format!("{}/f/{{$city}}", format!("http://{}", srv.addr()));
        match try_run_http_args(&[rec], vec!["get".into(), template], false) {
            Ok((p, _)) => {
                assert_eq!(p, vec!["/f/Boston".to_string()]);
                return;
            }
            Err(e) if peer_disconnected(&e) => last = e,
            Err(e) => panic!("{e}"),
        }
    }
    panic!("{last}");
}
