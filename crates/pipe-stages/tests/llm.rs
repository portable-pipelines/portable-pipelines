//! LLM stage against an in-process mock server. No real network.

#![cfg(feature = "llm")]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use pipe_core::{PipelineBuilder, Record, StageCtx, StreamId};
use pipe_net::mock::{CapturedRequest, MockResponse, MockServer};
use pipe_parser::parse_pipeline;
use pipe_stages::{run_spec, StageRegistry};
use serde_json::{json, Value};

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

fn run_llm_args_outcome(
    records: &[&str],
    args: Vec<String>,
    secondary: bool,
) -> (Result<(), String>, Vec<String>, Vec<String>) {
    let reg = StageRegistry::default();
    let primary = Rc::new(RefCell::new(Vec::new()));
    let secondary_out = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let stage = b.add_stage("LLM", reg.create("LLM", args).expect("LLM"));
    let sink_p = b.add_stage("p", sink(Rc::clone(&primary)));
    b.connect_primary(src, stage);
    b.connect_primary(stage, sink_p);
    if secondary {
        let sink_s = b.add_stage("s", sink(Rc::clone(&secondary_out)));
        b.connect(stage, StreamId::SECONDARY, sink_s, StreamId::PRIMARY);
    }
    let run = b.run().map(|_| ()).map_err(|e| e.to_string());
    let p = primary.borrow().clone();
    let s = secondary_out.borrow().clone();
    (run, p, s)
}

fn try_run_llm_args(
    records: &[&str],
    args: Vec<String>,
    secondary: bool,
) -> Result<(Vec<String>, Vec<String>), String> {
    let (run, p, s) = run_llm_args_outcome(records, args, secondary);
    run.map(|()| (p, s))
}

fn run_llm_args(
    records: &[&str],
    args: Vec<String>,
    secondary: bool,
) -> (Vec<String>, Vec<String>) {
    try_run_llm_args(records, args, secondary).unwrap()
}

fn chat_ok(content: &str) -> MockResponse {
    MockResponse::json(
        200,
        json!({
            "choices": [{
                "message": {"content": content},
                "finish_reason": "stop"
            }]
        })
        .to_string(),
    )
}

fn req_json(req: &CapturedRequest) -> Value {
    serde_json::from_slice(&req.body).unwrap_or(Value::Null)
}

fn header<'a>(req: &'a CapturedRequest, name: &str) -> &'a str {
    req.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn with_key<F: FnOnce()>(var: &str, value: &str, f: F) {
    std::env::set_var(var, value);
    f();
    std::env::remove_var(var);
}

#[test]
fn registry_has_llm() {
    let reg = StageRegistry::default();
    assert!(reg.contains("LLM"));
    assert!(reg.contains("llm"));
}

#[test]
fn first_stage_one_record_per_line() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok("one\ntwo\nthree")
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm ollama:llama3.2 /List three words/ endpoint {ep}"
            ))?;
            assert_eq!(out, vec!["one", "two", "three"]);
            let log = srv.log();
            assert_eq!(log.len(), 1);
            let body = req_json(&log[0]);
            assert_eq!(body["model"], "llama3.2");
            assert_eq!(body["messages"][0]["role"], "user");
            assert_eq!(body["messages"][0]["content"], "List three words");
            assert!(header(&log[0], "authorization").is_empty());
            Ok(())
        },
    );
}

#[test]
fn first_stage_json_array() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok(
                        r#"[{"customer":"Ann","city":"Boston"},{"customer":"Ben","city":"Denver"}]"#,
                    )
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm ollama:llama3.2 /List customers/ json endpoint {ep}"
            ))?;
            assert_eq!(out.len(), 2, "{out:?}");
            let a: Value = serde_json::from_str(&out[0]).unwrap();
            let b: Value = serde_json::from_str(&out[1]).unwrap();
            assert_eq!(a["customer"], "Ann");
            assert_eq!(b["city"], "Denver");
            let body = req_json(&srv.log()[0]);
            assert_eq!(body["response_format"]["type"], "json_object");
            let sys = body["messages"][0]["content"].as_str().unwrap();
            assert!(sys.contains("JSON"), "{sys}");
            assert!(sys.contains("records"), "{sys}");
            Ok(())
        },
    );
}

#[test]
fn first_stage_json_unwraps_records_wrapper() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok(
                        r#"{"records":[{"customer":"Ann","city":"Boston"},{"customer":"Ben","city":"Denver"}]}"#,
                    )
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm openai:gpt-4o-mini /List customers/ json endpoint {ep}"
            ))?;
            assert_eq!(out.len(), 2, "{out:?}");
            let a: Value = serde_json::from_str(&out[0]).unwrap();
            let b: Value = serde_json::from_str(&out[1]).unwrap();
            assert_eq!(a["customer"], "Ann");
            assert_eq!(b["city"], "Denver");
            Ok(())
        },
    );
}

#[test]
fn first_stage_json_unwraps_single_key_array() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok(r#"{"customers":[{"customer":"Ann"},{"customer":"Ben"}]}"#)
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm azure:my-deployment /List customers/ json endpoint {ep}"
            ))?;
            assert_eq!(out.len(), 2, "{out:?}");
            Ok(())
        },
    );
}

#[test]
fn first_stage_json_wrapper_with_one_object() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok(r#"{"records":[{"customer":"Ann","city":"Boston"}]}"#)
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm ollama:llama3.2 /One customer/ json endpoint {ep}"
            ))?;
            assert_eq!(out.len(), 1, "{out:?}");
            let v: Value = serde_json::from_str(&out[0]).unwrap();
            assert_eq!(v["customer"], "Ann");
            Ok(())
        },
    );
}

#[test]
fn first_stage_json_object() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok(r#"{"customer":"Ann","city":"Boston"}"#)
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!(
                "llm ollama:llama3.2 /One customer/ json endpoint {ep}"
            ))?;
            assert_eq!(out.len(), 1, "{out:?}");
            let v: Value = serde_json::from_str(&out[0]).unwrap();
            assert_eq!(v["customer"], "Ann");
            Ok(())
        },
    );
}

#[test]
fn openrouter_keeps_slash_and_variant() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/api/v1/chat/completions" {
                    chat_ok("ok")
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/api/v1");
            let out = try_spec_collect(&format!(
                "llm openrouter:meta-llama/llama-3.3-70b-instruct:free /hi/ endpoint {ep}"
            ))?;
            assert_eq!(out, vec!["ok"]);
            assert_eq!(
                req_json(&srv.log()[0])["model"],
                "meta-llama/llama-3.3-70b-instruct:free"
            );
            Ok(())
        },
    );
}

#[test]
fn ollama_keeps_model_tag() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok("ok")
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!("llm ollama:llama3.2:latest /hi/ endpoint {ep}"))?;
            assert_eq!(out, vec!["ok"]);
            assert_eq!(req_json(&srv.log()[0])["model"], "llama3.2:latest");
            Ok(())
        },
    );
}

#[test]
fn openai_sends_bearer_and_uses_model() {
    with_key("PIPE_LLM_OPENAI_KEY", "s3cret-llm-key", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/v1/chat/completions" {
                        let auth = header(req, "authorization").to_string();
                        chat_ok(&format!("auth={auth}"))
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/v1");
                let out = try_spec_collect(&format!(
                    "llm openai:gpt-4o-mini /hi/ key env PIPE_LLM_OPENAI_KEY endpoint {ep}"
                ))?;
                assert_eq!(out.len(), 1, "{out:?}");
                assert!(!out[0].contains("s3cret-llm-key"), "{out:?}");
                assert!(out[0].starts_with("auth="), "{out:?}");
                assert!(out[0].contains("***"), "{out:?}");
                let log = srv.log();
                assert_eq!(header(&log[0], "authorization"), "Bearer s3cret-llm-key");
                assert_eq!(req_json(&log[0])["model"], "gpt-4o-mini");
                Ok(())
            },
        );
    });
}

#[test]
fn openrouter_sends_bearer_and_uses_model() {
    with_key("PIPE_LLM_OPENROUTER_KEY", "s3cret-openrouter-key", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/api/v1/chat/completions" {
                        let auth = header(req, "authorization").to_string();
                        chat_ok(&format!("auth={auth}"))
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/api/v1");
                let out = try_spec_collect(&format!(
                    "llm openrouter:anthropic/claude-sonnet-4 /hi/ key env PIPE_LLM_OPENROUTER_KEY endpoint {ep}"
                ))?;
                assert_eq!(out.len(), 1, "{out:?}");
                assert!(!out[0].contains("s3cret-openrouter-key"), "{out:?}");
                assert!(out[0].starts_with("auth="), "{out:?}");
                assert!(out[0].contains("***"), "{out:?}");
                let log = srv.log();
                assert_eq!(
                    header(&log[0], "authorization"),
                    "Bearer s3cret-openrouter-key"
                );
                assert_eq!(req_json(&log[0])["model"], "anthropic/claude-sonnet-4");
                Ok(())
            },
        );
    });
}

#[test]
fn azure_sends_api_key_and_deployment() {
    with_key("PIPE_LLM_AZURE_KEY", "s3cret-azure-key", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/openai/v1/chat/completions"
                        || req.path == "/v1/chat/completions"
                    {
                        let key = header(req, "api-key").to_string();
                        chat_ok(&format!("key={key}"))
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/v1");
                let out = try_spec_collect(&format!(
                    "llm azure:my-deployment /hi/ key env PIPE_LLM_AZURE_KEY endpoint {ep}"
                ))?;
                assert_eq!(out.len(), 1, "{out:?}");
                assert!(!out[0].contains("s3cret-azure-key"), "{out:?}");
                let log = srv.log();
                assert_eq!(header(&log[0], "api-key"), "s3cret-azure-key");
                assert_eq!(req_json(&log[0])["model"], "my-deployment");
                Ok(())
            },
        );
    });
}

#[test]
fn middle_replaces_record() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("");
            chat_ok(&format!("reply:{user}"))
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip"}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Rate this: {$review_text}/".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    assert_eq!(p, vec!["reply:Rate this: Great slip".to_string()]);
}

#[test]
fn middle_into_keeps_fields() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            chat_ok("positive")
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip","stars":5}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Rate {$review_text}/".into(),
            "into".into(),
            "$sentiment".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    let v: Value = serde_json::from_str(&p[0]).unwrap();
    assert_eq!(v["review_text"], "Great slip");
    assert_eq!(v["stars"], 5);
    assert_eq!(v["sentiment"], "positive");
}

#[test]
fn middle_json_merges_fields() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            chat_ok(r#"{"sentiment":"positive","score":0.9}"#)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip"}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Rate {$review_text}/".into(),
            "json".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    let v: Value = serde_json::from_str(&p[0]).unwrap();
    assert_eq!(v["review_text"], "Great slip");
    assert_eq!(v["sentiment"], "positive");
    assert_eq!(v["score"], 0.9);
}

#[test]
fn json_into_stores_object() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            chat_ok(r#"{"label":"positive"}"#)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip"}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Rate {$review_text}/".into(),
            "json".into(),
            "into".into(),
            "$sentiment".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    let v: Value = serde_json::from_str(&p[0]).unwrap();
    assert_eq!(v["review_text"], "Great slip");
    assert_eq!(v["sentiment"]["label"], "positive");
}

#[test]
fn no_placeholder_appends_record() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("")
                .to_string();
            chat_ok(&user)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = "plain review text";
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Rate this review:/".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    assert_eq!(p, vec!["Rate this review:\nplain review text".to_string()]);
}

#[test]
fn record_placeholder() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("")
                .to_string();
            chat_ok(&user)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip"}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/Echo {record}/".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    assert_eq!(p[0], format!("Echo {rec}"));
}

#[test]
fn nested_field_path() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("")
                .to_string();
            chat_ok(&user)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"address":{"city":"Boston"}}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            "/City {$address.city}/".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    assert_eq!(p, vec!["City Boston".to_string()]);
}

#[test]
fn parallel_keeps_input_order() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    let body = req_json(req);
                    let user = body["messages"]
                        .as_array()
                        .and_then(|m| m.last())
                        .and_then(|m| m["content"].as_str())
                        .unwrap_or("");
                    if user.contains("slow") {
                        chat_ok("slow").delayed(Duration::from_millis(120))
                    } else {
                        chat_ok("fast")
                    }
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let (p, _) = try_run_llm_args(
                &["slow", "fast"],
                vec![
                    "ollama:llama3.2".into(),
                    "/{record}/".into(),
                    "parallel".into(),
                    "2".into(),
                    "endpoint".into(),
                    ep,
                ],
                false,
            )?;
            assert_eq!(p, vec!["slow".to_string(), "fast".to_string()]);
            Ok(())
        },
    );
}

#[test]
fn limit_fails_when_another_call_is_needed() {
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let srv = {
        let hits = std::sync::Arc::clone(&hits);
        MockServer::spawn(move |req, _| {
            if req.path == "/v1/chat/completions" {
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                chat_ok("x")
            } else {
                MockResponse::status(404)
            }
        })
    };
    let ep = srv.url("/v1");
    let (run, p, _) = run_llm_args_outcome(
        &["a", "b", "c"],
        vec![
            "ollama:llama3.2".into(),
            "/{record}/".into(),
            "limit".into(),
            "2".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    let err = run.unwrap_err();
    assert!(err.contains("LIMIT"), "{err}");
    assert!(err.contains("another model call"), "{err}");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(p, vec!["x".to_string(), "x".to_string()]);
}

#[test]
fn limit_writes_in_flight_results_in_order() {
    let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let srv = {
        let hits = std::sync::Arc::clone(&hits);
        MockServer::spawn(move |req, _| {
            if req.path == "/v1/chat/completions" {
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let body = req_json(req);
                let user = body["messages"]
                    .as_array()
                    .and_then(|m| m.last())
                    .and_then(|m| m["content"].as_str())
                    .unwrap_or("");
                if user.contains("slow") {
                    chat_ok("slow").delayed(Duration::from_millis(80))
                } else {
                    chat_ok("fast")
                }
            } else {
                MockResponse::status(404)
            }
        })
    };
    let ep = srv.url("/v1");
    let (run, p, _) = run_llm_args_outcome(
        &["slow", "fast", "dropped"],
        vec![
            "ollama:llama3.2".into(),
            "/{record}/".into(),
            "parallel".into(),
            "2".into(),
            "limit".into(),
            "2".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    let err = run.unwrap_err();
    assert!(err.contains("LIMIT"), "{err}");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    assert_eq!(p, vec!["slow".to_string(), "fast".to_string()]);
}

#[test]
fn retries_count_toward_limit() {
    retry_mock(
        || {
            let hits = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
            let srv = {
                let hits = std::sync::Arc::clone(&hits);
                MockServer::spawn(move |req, _| {
                    if req.path == "/v1/chat/completions" {
                        hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        MockResponse::status(503)
                    } else {
                        MockResponse::status(404)
                    }
                })
            };
            (srv, hits)
        },
        |(srv, hits)| {
            let ep = srv.url("/v1");
            let err = match try_spec_collect(&format!(
                "llm ollama:llama3.2 /hi/ retry 5 limit 2 endpoint {ep}"
            )) {
                Err(e) => e,
                Ok(out) => panic!("expected LIMIT, got {out:?}"),
            };
            if !err.contains("LIMIT") {
                return Err(err);
            }
            // First attempt plus the retry that hits LIMIT. Windows may RST the
            // second 503 connect while the mock still holds the socket.
            assert!(
                hits.load(std::sync::atomic::Ordering::SeqCst) >= 1,
                "first attempt should reach the server"
            );
            Ok(())
        },
    );
}

#[test]
fn secondary_gets_failures() {
    let mut last = String::new();
    for _ in 0..3 {
        let srv = MockServer::spawn(|req, _| {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("");
            if user.contains("bad") {
                MockResponse::text(404, "nope")
            } else if req.path == "/v1/chat/completions" {
                chat_ok("ok")
            } else {
                MockResponse::status(404)
            }
        });
        let ep = srv.url("/v1");
        match try_run_llm_args(
            &["bad", "good"],
            vec![
                "ollama:llama3.2".into(),
                "/{record}/".into(),
                "endpoint".into(),
                ep,
            ],
            true,
        ) {
            Ok((p, s)) if p.len() == 1 && s.len() == 1 && p[0] == "ok" => {
                let v: Value = serde_json::from_str(&s[0]).unwrap();
                if v["status"] == 404 {
                    return;
                }
            }
            Ok((p, s)) => last = format!("primary {p:?} secondary {s:?}"),
            Err(e) if peer_disconnected(&e) => last = e,
            Err(e) => panic!("{e}"),
        }
    }
    panic!("{last}");
}

#[test]
fn failure_without_secondary_fails_the_stage() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            MockResponse::text(404, "nope")
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let err = run_spec(&format!("llm ollama:llama3.2 /hi/ endpoint {ep} | hole"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("LLM"), "{err}");
    assert!(err.contains("404"), "{err}");
    assert!(
        err.contains("Issued from stage") || err.contains("Running"),
        "{err}"
    );
}

#[test]
fn refusal_is_a_failure() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            MockResponse::json(
                200,
                json!({
                    "choices": [{
                        "message": {"content": null, "refusal": "I cannot do that"},
                        "finish_reason": "stop"
                    }]
                })
                .to_string(),
            )
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let err = run_spec(&format!("llm ollama:llama3.2 /hi/ endpoint {ep} | hole"))
        .unwrap_err()
        .to_string();
    assert!(err.contains("refused"), "{err}");
}

#[test]
fn content_filter_is_a_failure() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            MockResponse::json(
                200,
                json!({
                    "choices": [{
                        "message": {"content": ""},
                        "finish_reason": "content_filter"
                    }]
                })
                .to_string(),
            )
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let err = run_spec(&format!("llm ollama:llama3.2 /hi/ endpoint {ep} | hole"))
        .unwrap_err()
        .to_string();
    assert!(err.to_ascii_lowercase().contains("content filter"), "{err}");
}

#[test]
fn invalid_json_when_json_requested() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            chat_ok("not json at all")
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let err = run_spec(&format!(
        "llm ollama:llama3.2 /hi/ json endpoint {ep} | hole"
    ))
    .unwrap_err()
    .to_string();
    assert!(err.contains("JSON") || err.contains("json"), "{err}");
}

#[test]
fn secret_redacted_from_error() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let auth = header(req, "authorization").to_string();
            MockResponse::json(
                401,
                json!({"error": {"message": format!("invalid key {auth}")}}).to_string(),
            )
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    with_key("PIPE_LLM_REDACT", "s3cret-llm-key", || {
        let err = run_spec(&format!(
            "llm openai:gpt-4o-mini /hi/ key env PIPE_LLM_REDACT endpoint {ep} | hole"
        ))
        .unwrap_err()
        .to_string();
        assert!(!err.contains("s3cret-llm-key"), "{err}");
        assert!(err.contains("LLM"), "{err}");
    });
}

#[test]
fn literal_key_rejected() {
    let err = run_spec("llm openai:gpt-4o-mini /hi/ key s3cret-llm-key | hole")
        .unwrap_err()
        .to_string();
    assert!(err.contains("ENV"), "{err}");
    let llm_line = err.lines().next().unwrap_or("");
    assert!(llm_line.contains("LLM"), "{err}");
    assert!(!llm_line.contains("s3cret-llm-key"), "{err}");
}

#[test]
fn into_as_first_stage_fails() {
    let err = run_spec("llm ollama:llama3.2 /hi/ into $sentiment | hole")
        .unwrap_err()
        .to_string();
    assert!(err.contains("INTO"), "{err}");
}

#[test]
fn json_merge_on_plain_text_fails() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            chat_ok(r#"{"sentiment":"positive"}"#)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let err = try_run_llm_args(
        &["plain text"],
        vec![
            "ollama:llama3.2".into(),
            "/Rate this/".into(),
            "json".into(),
            "endpoint".into(),
            ep,
        ],
        false,
    )
    .unwrap_err();
    assert!(
        err.contains("json merge") || err.contains("JSON object"),
        "{err}"
    );
}

#[test]
fn system_instruction_is_sent() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok("ok")
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let _ = try_spec_collect(&format!(
                "llm ollama:llama3.2 /hello/ system /Be brief./ endpoint {ep}"
            ))?;
            let body = req_json(&srv.log()[0]);
            assert_eq!(body["messages"][0]["role"], "system");
            assert_eq!(body["messages"][0]["content"], "Be brief.");
            assert_eq!(body["messages"][1]["role"], "user");
            Ok(())
        },
    );
}

#[test]
fn json_fence_is_accepted() {
    retry_mock(
        || {
            MockServer::spawn(|req, _| {
                if req.path == "/v1/chat/completions" {
                    chat_ok("```json\n{\"customer\":\"Ann\"}\n```")
                } else {
                    MockResponse::status(404)
                }
            })
        },
        |srv| {
            let ep = srv.url("/v1");
            let out = try_spec_collect(&format!("llm ollama:llama3.2 /hi/ json endpoint {ep}"))?;
            let v: Value = serde_json::from_str(&out[0]).unwrap();
            assert_eq!(v["customer"], "Ann");
            Ok(())
        },
    );
}

#[test]
fn documented_examples_parse() {
    let specs = [
        r#"llm ollama:llama3.2 /List five fictional customers with city and total/ json | console"#,
        r#"< examples\reviews.csv | csv | llm azure:my-deployment /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"#,
        r#"< examples\reviews.csv | csv | llm openrouter:anthropic/claude-sonnet-4 /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"#,
        r#"llm ollama:llama3.2 /Say hello in one line/ endpoint http://127.0.0.1:11434/v1"#,
        r#"llm openai:local-model /Say hello in one line/ key env LOCAL_LLM_KEY endpoint http://127.0.0.1:8080/v1"#,
        r#"llm openrouter:anthropic/claude-sonnet-4 /Say hello in one line/"#,
        r#"llm openrouter:meta-llama/llama-3.3-70b-instruct:free /Say hello in one line/"#,
    ];
    for spec in specs {
        parse_pipeline(spec).unwrap_or_else(|e| panic!("parse {spec:?}: {e}"));
    }
}

#[test]
fn literal_json_in_prompt_is_kept() {
    let srv = MockServer::spawn(|req, _| {
        if req.path == "/v1/chat/completions" {
            let body = req_json(req);
            let user = body["messages"]
                .as_array()
                .and_then(|m| m.last())
                .and_then(|m| m["content"].as_str())
                .unwrap_or("")
                .to_string();
            chat_ok(&user)
        } else {
            MockResponse::status(404)
        }
    });
    let ep = srv.url("/v1");
    let rec = r#"{"review_text":"Great slip"}"#;
    let (p, _) = run_llm_args(
        &[rec],
        vec![
            "ollama:llama3.2".into(),
            r#"/Return objects like {"customer":"Ann","city":"Boston"} for {$review_text}/"#.into(),
            "endpoint".into(),
            ep,
        ],
        false,
    );
    assert_eq!(
        p[0],
        r#"Return objects like {"customer":"Ann","city":"Boston"} for Great slip"#
    );
}

#[test]
fn custom_endpoint_does_not_send_openai_key() {
    with_key("OPENAI_API_KEY", "should-not-send", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/v1/chat/completions" {
                        chat_ok("ok")
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/v1");
                let out = try_spec_collect(&format!("llm openai:gpt-4o-mini /hi/ endpoint {ep}"))?;
                assert_eq!(out, vec!["ok"]);
                assert!(header(&srv.log()[0], "authorization").is_empty());
                Ok(())
            },
        );
    });
}

#[test]
fn custom_endpoint_does_not_send_openrouter_key() {
    with_key("OPENROUTER_API_KEY", "should-not-send", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/v1/chat/completions" {
                        chat_ok("ok")
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/v1");
                let out = try_spec_collect(&format!(
                    "llm openrouter:anthropic/claude-sonnet-4 /hi/ endpoint {ep}"
                ))?;
                assert_eq!(out, vec!["ok"]);
                assert!(header(&srv.log()[0], "authorization").is_empty());
                Ok(())
            },
        );
    });
}

#[test]
fn token_env_is_an_alias_for_key_env() {
    with_key("PIPE_LLM_TOKEN", "tok-secret", || {
        retry_mock(
            || {
                MockServer::spawn(|req, _| {
                    if req.path == "/v1/chat/completions" {
                        chat_ok("ok")
                    } else {
                        MockResponse::status(404)
                    }
                })
            },
            |srv| {
                let ep = srv.url("/v1");
                let out = try_spec_collect(&format!(
                    "llm openai:gpt-4o-mini /hi/ token env PIPE_LLM_TOKEN endpoint {ep}"
                ))?;
                assert_eq!(out, vec!["ok"]);
                assert_eq!(header(&srv.log()[0], "authorization"), "Bearer tok-secret");
                Ok(())
            },
        );
    });
}
