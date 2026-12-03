//! JSON and CSV stages, plus `$field` in SPEC and PICK.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pipe_core::{PipelineBuilder, Record, StageCtx, StreamId, TraceConfig};
use pipe_stages::{run_spec, StageRegistry};

fn run_spec_collect(spec: &str) -> Vec<String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let sink_out = Rc::clone(&collected);
    let mut reg = StageRegistry::default();
    reg.register(">>COLLECT", {
        let sink_out = Rc::clone(&sink_out);
        move |_| pipe_stages::collect_to(Rc::clone(&sink_out))
    });
    let full = format!("{spec} | >>COLLECT");
    let parsed = pipe_parser::parse_pipeline(&full).expect("parse");
    pipe_stages::run_parsed(&parsed, &reg).unwrap();
    let result = collected.borrow().clone();
    result
}

fn err_of(spec: &str) -> String {
    run_spec(spec).unwrap_err().to_string()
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

fn run_both(records: &[&str], args: &[&str]) -> (Vec<String>, Vec<String>) {
    let reg = StageRegistry::default();
    let primary = Rc::new(RefCell::new(Vec::new()));
    let secondary = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let stage = b.add_stage(
        "PICK",
        reg.create("PICK", args.iter().map(|a| (*a).to_string()).collect())
            .expect("PICK"),
    );
    let sink_p = b.add_stage("p", sink(Rc::clone(&primary)));
    let sink_s = b.add_stage("s", sink(Rc::clone(&secondary)));
    b.connect_primary(src, stage);
    b.connect(stage, StreamId::PRIMARY, sink_p, StreamId::PRIMARY);
    b.connect(stage, StreamId::SECONDARY, sink_s, StreamId::PRIMARY);
    b.run().unwrap();
    let p = primary.borrow().clone();
    let s = secondary.borrow().clone();
    (p, s)
}

#[test]
fn registry_has_json_and_csv() {
    let reg = StageRegistry::default();
    assert!(reg.contains("JSON"));
    assert!(reg.contains("CSV"));
    assert!(reg.contains("json"));
    assert!(reg.contains("csv"));
}

#[test]
fn json_add_then_spec_and_pick() {
    let out = run_spec_collect(
        r#"literal {"customer":"Ann","qty":3,"amount":120} | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next"#,
    );
    assert_eq!(out, vec!["Ann spent 360"]);
}

#[test]
fn json_set_overwrite_and_get() {
    let out = run_spec_collect(r#"literal {"n":1} | json set $n = $n + 4 | json get $n"#);
    assert_eq!(out, vec!["5"]);
}

#[test]
fn json_add_existing_is_an_error() {
    let err = err_of(r#"literal {"n":1} | json add $n = 2 | hole"#);
    assert!(err.contains("already exists"), "{err}");
    assert!(err.contains("JSON:"), "{err}");
}

#[test]
fn json_delete_keep_and_missing_get() {
    let out = run_spec_collect(r#"literal {"a":1,"b":2,"c":3} | json delete $b | json keep $a $c"#);
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["a"], 1);
    assert_eq!(v["c"], 3);
    assert!(v.get("b").is_none());
    let err = err_of(r#"literal {"a":1} | json get $missing | hole"#);
    assert!(err.contains("field $missing is missing"), "{err}");
    let err = err_of(r#"literal {"a":1} | json get missing | hole"#);
    assert!(err.contains("field missing is missing"), "{err}");
    assert!(
        !err.contains("field $missing is missing"),
        "bare name should not grow a dollar sign: {err}"
    );
}

#[test]
fn json_string_concat_and_nested() {
    let out = run_spec_collect(
        r#"literal {"user":{"customer":"Ann"},"city":"Oslo"} | json add $greet = "hi " + $user.customer | spec $greet 1 / in / next $city next"#,
    );
    assert_eq!(out, vec!["hi Ann in Oslo"]);
}

#[test]
fn json_preserves_nested_object_on_passthrough() {
    let out = run_spec_collect(
        r#"literal {"user":{"customer":"Ann","tags":["a","b"]},"n":1} | copy | json get $user"#,
    );
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["customer"], "Ann");
    assert_eq!(v["tags"][1], "b");
}

#[test]
fn json_unicode_and_empty_string() {
    let out = run_spec_collect(
        r#"literal {"customer":"Année","note":""} | spec $customer 1 /:/ next $note next"#,
    );
    assert_eq!(out, vec!["Année:"]);
}

#[test]
fn json_non_object_is_a_clear_error() {
    for spec in [
        r#"literal hello | json get $customer | hole"#,
        r#"literal [1,2] | json add $n = 1 | hole"#,
        r#"literal hello | spec $customer 1 | hole"#,
        r#"literal hello | pick $customer == /x/ | hole"#,
    ] {
        let err = err_of(spec);
        assert!(
            err.contains("not a JSON object"),
            "expected object error for {spec}: {err}"
        );
        assert!(!err.to_ascii_lowercase().contains("panic"), "{err}");
    }
}

#[test]
fn json_large_integer_stays_integer() {
    let out = run_spec_collect(r#"literal {"n":9007199254740993} | json get $n"#);
    assert_eq!(out, vec!["9007199254740993"]);
}

#[test]
fn json_integer_vs_float() {
    let out = run_spec_collect(r#"literal {"a":1,"b":1.5} | json add $c = $a * $b | json get $c"#);
    assert_eq!(out, vec!["1.5"]);
    let whole = run_spec_collect(r#"literal {"a":2,"b":5} | json add $c = $a * $b | json get $c"#);
    assert_eq!(whole, vec!["10"]);
}

#[test]
fn pick_json_number_does_not_need_text_parse() {
    let rec = r#"{"total":120}"#;
    let (p, s) = run_both(&[rec], &["$total", ">", "/100/"]);
    assert_eq!(p, vec![rec]);
    assert!(s.is_empty());
}

#[test]
fn pick_json_string_compare() {
    let east = r#"{"region":"East"}"#;
    let west = r#"{"region":"West"}"#;
    let (p, s) = run_both(&[east, west], &["$region", "==", "/East/"]);
    assert_eq!(p, vec![east]);
    assert_eq!(s, vec![west]);
}

#[test]
fn pick_missing_field_is_not_selected() {
    let rec = r#"{"region":"East"}"#;
    let (p, s) = run_both(&[rec], &["$amount", ">", "/0/"]);
    assert!(p.is_empty(), "{p:?}");
    assert_eq!(s, vec![rec]);
}

#[test]
fn spec_missing_field_is_empty() {
    let out =
        run_spec_collect(r#"literal {"customer":"Ann"} | spec $customer 1 /:/ next $missing next"#);
    assert_eq!(out, vec!["Ann:"]);
}

#[test]
fn spec_plain_text_without_dollar_is_unchanged() {
    let out = run_spec_collect("literal hello| spec 1-* 1 /*/ next");
    assert_eq!(out, vec!["hello*"]);
}

#[test]
fn copy_passes_json_text_through() {
    let src = r#"{"a":1}"#;
    let out = run_spec_collect(&format!("literal {src}| copy"));
    assert_eq!(out, vec![src]);
}

#[test]
fn csv_reader_detects_numbers_and_strings() {
    let out = run_spec_collect(
        "literal Ann,3,40,East| literal customer,qty,price,region| csv | json get $qty",
    );
    assert_eq!(out, vec!["3"]);
    let region = run_spec_collect(
        "literal Ann,3,40,East| literal customer,qty,price,region| csv | json get $region",
    );
    assert_eq!(region, vec!["East"]);
}

#[test]
fn csv_strings_keeps_digits_as_text() {
    let out = run_spec_collect("literal 007,3| literal code,n| csv strings | json get $code");
    assert_eq!(out, vec!["007"]);
}

#[test]
fn csv_quoted_comma_and_quote() {
    let out = run_spec_collect(
        r#"strliteral /Ann,"x,y","say ""hi"""/| strliteral /customer,note,msg/ | csv | spec $note 1 / :: / next $msg next"#,
    );
    assert_eq!(out, vec![r#"x,y :: say "hi""#]);
}

#[test]
fn csv_empty_field_and_unicode() {
    let out = run_spec_collect(
        "literal Année,,Oslo| literal customer,note,city| csv | spec $customer 1 /:/ next $note next /:/ next $city next",
    );
    assert_eq!(out, vec!["Année::Oslo"]);
}

#[test]
fn csv_leading_zeros_stay_strings() {
    let out = run_spec_collect("literal 007| literal zip| csv | json get $zip");
    assert_eq!(out, vec!["007"]);
}

#[test]
fn csv_write_round_trip_and_quoting() {
    let out =
        run_spec_collect(r#"literal Ann,"x,y",3| literal customer,note,qty| csv | csv write"#);
    assert_eq!(out, vec!["customer,note,qty", r#"Ann,"x,y",3"#]);
}

#[test]
fn csv_write_rejects_plain_text() {
    let err = err_of("literal hello | csv write | hole");
    assert!(err.contains("not a JSON object"), "{err}");
}

#[test]
fn csv_quoted_newline_joins_records() {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage(
        "src",
        emit(&[r#"customer,note"#, r#"Ann,"hello"#, r#"world""#]),
    );
    let csv = b.add_stage(
        "CSV",
        StageRegistry::default().create("CSV", vec![]).expect("CSV"),
    );
    let spec = b.add_stage(
        "SPEC",
        StageRegistry::default()
            .create("SPEC", vec!["$note".into(), "1".into()])
            .expect("SPEC"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, csv);
    b.connect_primary(csv, spec);
    b.connect_primary(spec, sink_p);
    b.run().unwrap();
    let out = collected.borrow().clone();
    assert_eq!(out, vec!["hello\nworld"]);
}

#[test]
fn csv_then_pick_and_spec() {
    let out = run_spec_collect(
        "literal Cam,200,East,2| literal Ben,80,West,1| literal Ann,120,East,3| literal customer,amount,region,qty| csv | pick $region == /East/ | spec $customer 1 / / next $amount next",
    );
    assert_eq!(out, vec!["Ann 120", "Cam 200"]);
}

#[test]
fn spec_array_index_dot_and_brackets() {
    let rec =
        r#"{"books":[{"title":"Dune","copies":3},{"title":"Emma","copies":1}],"tags":["a","b"]}"#;
    let sku = run_spec_collect(&format!("literal {rec} | spec $books.0.title 1"));
    assert_eq!(sku, vec!["Dune"]);
    let sku_b = run_spec_collect(&format!("literal {rec} | spec $books[1].title 1"));
    assert_eq!(sku_b, vec!["Emma"]);
    let last = run_spec_collect(&format!("literal {rec} | spec $tags.-1 1"));
    assert_eq!(last, vec!["b"]);
    let last_b = run_spec_collect(&format!("literal {rec} | spec $tags[-1] 1"));
    assert_eq!(last_b, vec!["b"]);
    let missing = run_spec_collect(&format!("literal {rec} | spec $books.9.title 1"));
    assert_eq!(missing, vec![""]);
    let tags = run_spec_collect(&format!("literal {rec} | spec $tags 1"));
    assert_eq!(tags, vec![r#"["a","b"]"#]);
}

#[test]
fn pick_array_index_number_and_missing() {
    let rec = r#"{"books":[{"copies":2},{"copies":10}]}"#;
    let (p, s) = run_both(&[rec], &["$books.0.copies", ">", "/5/"]);
    assert!(p.is_empty(), "{p:?}");
    assert_eq!(s, vec![rec]);
    let (p, s) = run_both(&[rec], &["$books.1.copies", ">", "/5/"]);
    assert_eq!(p, vec![rec]);
    assert!(s.is_empty());
    let (p, s) = run_both(&[rec], &["$books.9.copies", ">", "/0/"]);
    assert!(p.is_empty(), "{p:?}");
    assert_eq!(s, vec![rec]);
}

#[test]
fn json_get_and_add_use_array_index() {
    let rec = r#"{"books":[{"title":"Dune","copies":3}]}"#;
    let sku = run_spec_collect(&format!("literal {rec} | json get $books.0.title"));
    assert_eq!(sku, vec!["Dune"]);
    let bump = run_spec_collect(&format!(
        "literal {rec} | json set $books.0.copies = $books.0.copies + 1 | json get $books.0.copies"
    ));
    assert_eq!(bump, vec!["4"]);
}

#[test]
fn json_add_slash_string_and_quoted_string() {
    let slash = run_spec_collect(
        r#"strliteral /{"city":"Oslo"}/ | json add $shout = $city + /!/ | json get $shout"#,
    );
    assert_eq!(slash, vec!["Oslo!"]);
    let quoted = run_spec_collect(
        r#"strliteral /{"city":"Oslo"}/ | json add $shout = $city + "!" | json get $shout"#,
    );
    assert_eq!(quoted, vec!["Oslo!"]);
    let div = run_spec_collect(
        r#"literal {"qty":8,"price":2} | json add $n = $qty / $price | json get $n"#,
    );
    assert_eq!(div, vec!["4"]);
}

#[test]
fn json_split_objects_and_keep() {
    let rec = r#"{"branch":"Downtown","books":[{"title":"Dune","copies":3},{"title":"Emma","copies":1}]}"#;
    let skus = run_spec_collect(&format!(
        "literal {rec} | json split $books | spec $title 1"
    ));
    assert_eq!(skus, vec!["Dune", "Emma"]);
    let kept = run_spec_collect(&format!(
        "literal {rec} | json split $books keep | spec $branch 1 / / next $title next"
    ));
    assert_eq!(kept, vec!["Downtown Dune", "Downtown Emma"]);
}

#[test]
fn json_split_scalars_empty_missing_and_non_array() {
    let scalars =
        run_spec_collect(r#"literal {"tags":["a","b"]} | json split $tags | spec $value 1"#);
    assert_eq!(scalars, vec!["a", "b"]);
    let empty = run_spec_collect(r#"literal {"tags":[]} | json split $tags"#);
    assert!(empty.is_empty(), "{empty:?}");
    let missing = err_of(r#"literal {"n":1} | json split $tags | hole"#);
    assert!(missing.contains("field $tags is missing"), "{missing}");
    let missing_bare = err_of(r#"literal {"n":1} | json split tags | hole"#);
    assert!(
        missing_bare.contains("field tags is missing"),
        "{missing_bare}"
    );
    assert!(
        !missing_bare.contains("$tags"),
        "bare name should not grow a dollar sign: {missing_bare}"
    );
    let not_arr = err_of(r#"literal {"n":1} | json split $n | hole"#);
    assert!(not_arr.contains("$n is not a JSON array"), "{not_arr}");
    let not_arr_bare = err_of(r#"literal {"n":1} | json split n | hole"#);
    assert!(
        not_arr_bare.contains("n is not a JSON array"),
        "{not_arr_bare}"
    );
    assert!(
        !not_arr_bare.contains("$n is not"),
        "bare name should not grow a dollar sign: {not_arr_bare}"
    );
}

#[test]
fn json_split_mixed_and_nested_arrays() {
    let mixed =
        run_spec_collect(r#"literal {"xs":[1,"café",{"k":true},null,[2,3]]} | json split $xs"#);
    assert_eq!(mixed.len(), 5);
    let v0: serde_json::Value = serde_json::from_str(&mixed[0]).unwrap();
    assert_eq!(v0["value"], 1);
    let v1: serde_json::Value = serde_json::from_str(&mixed[1]).unwrap();
    assert_eq!(v1["value"], "café");
    let v2: serde_json::Value = serde_json::from_str(&mixed[2]).unwrap();
    assert_eq!(v2["k"], true);
    let v3: serde_json::Value = serde_json::from_str(&mixed[3]).unwrap();
    assert!(v3["value"].is_null());
    let v4: serde_json::Value = serde_json::from_str(&mixed[4]).unwrap();
    assert_eq!(v4["value"], serde_json::json!([2, 3]));
}

#[test]
fn json_collect_round_trip_with_split() {
    let rec = r#"{"books":[{"title":"Dune"},{"title":"Emma"}]}"#;
    let out = run_spec_collect(&format!(
        "literal {rec} | json split $books | json collect $books | json get $books"
    ));
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v, serde_json::json!([{"title":"Dune"},{"title":"Emma"}]));
    let empty = run_spec_collect("literal {\"tags\":[]} | json split $tags | json collect $tags");
    let v: serde_json::Value = serde_json::from_str(&empty[0]).unwrap();
    assert_eq!(v, serde_json::json!({"tags":[]}));
}

#[test]
fn json_array_compact_and_pretty_and_scalars() {
    let compact = run_spec_collect(
        r#"literal [{"customer":"Ann"},{"customer":"Cam"}] | json array | spec $customer 1"#,
    );
    assert_eq!(compact, vec!["Ann", "Cam"]);
    let scalars = run_spec_collect(r#"literal [1,2,3] | json array | spec $value 1"#);
    assert_eq!(scalars, vec!["1", "2", "3"]);
    let nested = run_spec_collect(r#"literal [[1],[2,3]] | json array"#);
    let v0: serde_json::Value = serde_json::from_str(&nested[0]).unwrap();
    assert_eq!(v0["value"], serde_json::json!([1]));
    let empty = run_spec_collect("literal [] | json array");
    assert!(empty.is_empty(), "{empty:?}");
    let not_arr = err_of(r#"literal {"a":1} | json array | hole"#);
    assert!(not_arr.contains("not a JSON array"), "{not_arr}");
    let bad = err_of("literal [1,} | json array | hole");
    assert!(
        bad.contains("invalid JSON") || bad.contains("not a JSON"),
        "{bad}"
    );
}

#[test]
fn json_array_pretty_printed_records() {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage(
        "src",
        emit(&[
            "[",
            r#"  {"customer":"Ann","city":"Oslo"},"#,
            r#"  {"customer":"Cam","city":"Leeds"}"#,
            "]",
        ]),
    );
    let arr = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["ARRAY".into()])
            .expect("JSON"),
    );
    let spec = b.add_stage(
        "SPEC",
        StageRegistry::default()
            .create(
                "SPEC",
                vec![
                    "$customer".into(),
                    "1".into(),
                    "/ /".into(),
                    "next".into(),
                    "$city".into(),
                    "next".into(),
                ],
            )
            .expect("SPEC"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, arr);
    b.connect_primary(arr, spec);
    b.connect_primary(spec, sink_p);
    b.run().unwrap();
    assert_eq!(
        collected.borrow().clone(),
        vec!["Ann Oslo".to_string(), "Cam Leeds".to_string()]
    );
}

#[test]
fn json_array_unclosed_and_unicode() {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(&["[", r#"  {"customer":"Année"}"#]));
    let arr = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["ARRAY".into()])
            .expect("JSON"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, arr);
    b.connect_primary(arr, sink_p);
    let err = b.run().unwrap_err().to_string();
    assert!(err.contains("unclosed"), "{err}");

    let uni = run_spec_collect(r#"literal [{"customer":"Année"}] | json array | spec $customer 1"#);
    assert_eq!(uni, vec!["Année"]);
}

#[test]
fn json_array_deep_nested_does_not_panic() {
    let deep = "[[[[]]]]";
    let out = run_spec_collect(&format!("literal {deep} | json array"));
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert!(v["value"].is_array());
}

#[test]
fn json_split_and_array_huge() {
    let n = 100_000;
    let items: Vec<serde_json::Value> = (0..n).map(|i| serde_json::json!({"n": i})).collect();
    let rec = serde_json::json!({"books": items.clone()});
    let rec_s = serde_json::to_string(&rec).unwrap();
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(&[&rec_s]));
    let split = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["SPLIT".into(), "books".into()])
            .expect("JSON"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, split);
    b.connect_primary(split, sink_p);
    b.run().unwrap();
    assert_eq!(collected.borrow().len(), n);

    let arr_s = serde_json::to_string(&serde_json::Value::Array(items)).unwrap();
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(&[&arr_s]));
    let arr = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["ARRAY".into()])
            .expect("JSON"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, arr);
    b.connect_primary(arr, sink_p);
    b.run().unwrap();
    assert_eq!(collected.borrow().len(), n);
}

#[test]
fn json_non_object_still_errors_except_array_verb() {
    let err = err_of(r#"literal [1,2,3] | json get $value | hole"#);
    assert!(err.contains("not a JSON object"), "{err}");
    let err = err_of(r#"literal hello | spec $customer 1 | hole"#);
    assert!(err.contains("not a JSON object"), "{err}");
}

#[test]
fn json_index_preserves_large_int_and_unicode() {
    let rec = r#"{"books":[{"n":9007199254740993,"note":"café"}]}"#;
    let n = run_spec_collect(&format!("literal {rec} | json get $books.0.n"));
    assert_eq!(n, vec!["9007199254740993"]);
    let item = run_spec_collect(&format!("literal {rec} | spec $books.0.note 1"));
    assert_eq!(item, vec!["café"]);
}

#[test]
fn spec_object_numeric_key_dot_and_brackets() {
    let rec = r#"{"aisles":{"0":"Fiction","1":"History"}}"#;
    let zero = run_spec_collect(&format!("literal {rec} | spec $aisles.0 1"));
    assert_eq!(zero, vec!["Fiction"]);
    let one = run_spec_collect(&format!("literal {rec} | spec $aisles[1] 1"));
    assert_eq!(one, vec!["History"]);
    let missing = run_spec_collect(&format!("literal {rec} | spec $aisles.2 1"));
    assert_eq!(missing, vec![""]);
}

#[test]
fn csv_strings_times_string_is_an_error() {
    let err = err_of(
        "literal Ann,3| literal customer,qty| csv strings | json add $doubled = $qty * 2 | hole",
    );
    assert!(err.contains("JSON:"), "{err}");
    assert!(err.contains("STRINGS"), "{err}");
    assert!(
        err.contains('*') || err.contains("cannot use the string"),
        "{err}"
    );
    let concat = run_spec_collect(
        "literal Ann,3| literal customer,qty| csv strings | json add $doubled = $qty + $qty | json get $doubled",
    );
    assert_eq!(concat, vec!["33"]);
    let numeric = run_spec_collect(
        "literal Ann,3| literal customer,qty| csv | json add $doubled = $qty * 2 | json get $doubled",
    );
    assert_eq!(numeric, vec!["6"]);
}

#[test]
fn pick_bang_not_equal() {
    let east = r#"{"region":"East"}"#;
    let west = r#"{"region":"West"}"#;
    let (p, s) = run_both(&[east, west], &["$region", "!==", "/West/"]);
    assert_eq!(p, vec![east]);
    assert_eq!(s, vec![west]);
    let low = r#"{"amount":80}"#;
    let high = r#"{"amount":120}"#;
    let (p, s) = run_both(&[low, high], &["$amount", "!=", "/80/"]);
    assert_eq!(p, vec![high]);
    assert_eq!(s, vec![low]);
    let err = err_of(r#"literal {"amount":80} | pick $amount /= /0/ | hole"#);
    assert!(err.contains("PICK:"), "{err}");
    assert!(err.contains("!="), "{err}");
    assert!(err.contains("clashes"), "{err}");
}

#[test]
fn pick_numeric_op_on_text_suggests_string_op() {
    let err = err_of(r#"literal {"region":"East"} | pick $region != /East/ | hole"#);
    assert!(err.contains("PICK:"), "{err}");
    assert!(
        err.contains("!= compares numbers, but $region holds the text East"),
        "{err}"
    );
    assert!(err.contains("Use !== to compare text"), "{err}");

    let err = err_of(r#"literal {"region":"East"} | pick $region > /East/ | hole"#);
    assert!(
        err.contains("> compares numbers, but $region holds the text East"),
        "{err}"
    );
    assert!(err.contains("Use >> to compare text"), "{err}");

    let err = err_of(r#"literal {"region":"East"} | pick $region ^= /East/ | hole"#);
    assert!(
        err.contains("^= compares numbers, but $region holds the text East"),
        "{err}"
    );
    assert!(err.contains("Use ^== to compare text"), "{err}");

    // A missing field still fails the comparison; it is not this error.
    let dropped = run_spec_collect(r#"literal {"region":"East"} | pick $price != /0/"#);
    assert!(dropped.is_empty(), "{dropped:?}");
}

#[test]
fn sort_locate_change_json_field() {
    let out = run_spec_collect(
        r#"literal {"customer":"Cam","region":"East"}| literal {"customer":"Ben","region":"West"}| literal {"customer":"Ann","region":"East"}| sort $region $customer | spec $customer 1 / / next $region next"#,
    );
    assert_eq!(out, vec!["Ann East", "Cam East", "Ben West"]);
    let west = run_spec_collect(
        r#"literal {"customer":"Ann","region":"East"}| literal {"customer":"Ben","region":"West"}| locate $region /West/ | spec $customer 1"#,
    );
    assert_eq!(west, vec!["Ben"]);
    let not_west = run_spec_collect(
        r#"literal {"customer":"Ann","region":"East"}| literal {"customer":"Ben","region":"West"}| nlocate $region /West/ | spec $customer 1"#,
    );
    assert_eq!(not_west, vec!["Ann"]);
    let changed = run_spec_collect(
        r#"literal {"customer":"Ann","region":"East"}| change $region /East/North/"#,
    );
    let v: serde_json::Value = serde_json::from_str(&changed[0]).unwrap();
    assert_eq!(v["region"], "North");
    assert_eq!(v["customer"], "Ann");
}

#[test]
fn sort_locate_change_non_object_is_an_error() {
    for spec in [
        "literal hello | sort $city | hole",
        "literal hello | locate $city /x/ | hole",
        "literal hello | nlocate $city /x/ | hole",
        "literal hello | change $city /a/b/ | hole",
    ] {
        let err = err_of(spec);
        assert!(
            err.contains("not a JSON object"),
            "expected object error for {spec}: {err}"
        );
    }
}

#[test]
fn sort_locate_missing_field_is_empty() {
    // Cascaded LITERAL writes in reverse, so Ann is listed second and is written first.
    let sorted = run_spec_collect(
        r#"literal {"customer":"Ben"}| literal {"customer":"Ann"}| sort $region | spec $customer 1"#,
    );
    assert_eq!(sorted, vec!["Ann", "Ben"]);
    let none = run_spec_collect(r#"literal {"customer":"Ann"}| locate $region /East/"#);
    assert!(none.is_empty(), "{none:?}");
}

fn run_objects(records: &[&str]) -> Vec<String> {
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let json = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["OBJECTS".into()])
            .expect("JSON"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, json);
    b.connect_primary(json, sink_p);
    b.run().unwrap();
    let result = collected.borrow().clone();
    result
}

fn err_objects(records: &[&str]) -> String {
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let json = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["OBJECTS".into()])
            .expect("JSON"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::new(RefCell::new(Vec::new()))));
    b.connect_primary(src, json);
    b.connect_primary(json, sink_p);
    b.run().unwrap_err().to_string()
}

#[test]
fn json_objects_two_in_one_record() {
    let out = run_objects(&[r#"{"title":"A"}{"title":"B"}"#]);
    assert_eq!(
        out,
        vec![
            r#"{"title":"A"}"#.to_string(),
            r#"{"title":"B"}"#.to_string()
        ]
    );
}

#[test]
fn json_objects_pretty_printed_and_nested() {
    let out = run_objects(&[
        "{",
        r#"  "title": "A","#,
        r#"  "inner": {"n": 1, "tags": ["x", "y"]}"#,
        "}",
        "{",
        r#"  "title": "B""#,
        "}",
    ]);
    let a: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(a["title"], "A");
    assert_eq!(a["inner"]["n"], 1);
    assert_eq!(a["inner"]["tags"][1], "y");
    let b: serde_json::Value = serde_json::from_str(&out[1]).unwrap();
    assert_eq!(b["title"], "B");
}

#[test]
fn json_objects_braces_and_escaped_quotes_in_strings() {
    let out = run_objects(&[r#"{"s":"say \"hi\" and {braces}"}{"n":1}"#]);
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["s"], "say \"hi\" and {braces}");
    assert_eq!(out[1], r#"{"n":1}"#);
}

#[test]
fn json_objects_empty_whitespace_and_crlf() {
    assert!(run_objects(&[""]).is_empty());
    assert!(run_objects(&["  ", "\t", ""]).is_empty());
    let out = run_objects(&["{\r\n  \"title\": \"A\"\r\n}\r\n{\r\n  \"title\": \"B\"\r\n}"]);
    assert_eq!(
        out,
        vec![
            r#"{"title":"A"}"#.to_string(),
            r#"{"title":"B"}"#.to_string()
        ]
    );
}

#[test]
fn json_objects_crlf_file_via_disk() {
    let path = std::env::temp_dir().join(format!(
        "cms-pipelines-json-objects-crlf-{}.json",
        std::process::id()
    ));
    std::fs::write(
        &path,
        b"{\r\n  \"title\": \"A\"\r\n}\r\n{\r\n  \"title\": \"B\"\r\n}\r\n",
    )
    .unwrap();
    let spec = format!("< {} | json objects | spec $title 1", path.display());
    let out = run_spec_collect(&spec);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out, vec!["A".to_string(), "B".to_string()]);
}

#[test]
fn json_objects_malformed_incomplete_and_trailing() {
    let bad = err_objects(&[r#"{"a":1,}"#]);
    assert!(bad.contains("invalid JSON"), "{bad}");
    let unclosed = err_objects(&["{", r#"  "title": "A""#]);
    assert!(unclosed.contains("unclosed"), "{unclosed}");
    let trailing = err_objects(&[r#"{"a":1} hello"#]);
    assert!(trailing.contains("not a JSON object"), "{trailing}");
}

#[test]
fn json_objects_rejects_array_and_keeps_json_array_working() {
    let err = err_objects(&[r#"[{"title":"A"}]"#]);
    assert!(err.contains("json array"), "{err}");
    assert!(err.contains("not a JSON object"), "{err}");
    let still = run_spec_collect(
        r#"literal [{"customer":"Ann"},{"customer":"Cam"}] | json array | spec $customer 1"#,
    );
    assert_eq!(still, vec!["Ann", "Cam"]);
}

#[test]
fn json_objects_mongo_shell_is_not_converted() {
    let err = err_objects(&[r#"{ "_id" : ObjectId("507f1f77bcf86cd799439011"), "title": "A" }"#]);
    assert!(err.contains("ObjectId"), "{err}");
    assert!(err.contains("not standard JSON"), "{err}");
    assert!(err.contains("does not convert"), "{err}");
    assert!(err.contains("Extended JSON"), "{err}");
    let iso = err_objects(&[r#"{ "when": ISODate("2024-01-01T00:00:00Z") }"#]);
    assert!(
        iso.contains("ISODate") || iso.contains("not standard JSON"),
        "{iso}"
    );
    let numbers = err_objects(&[r#"{ "n": NumberLong(1), "m": NumberInt(2) }"#]);
    assert!(
        numbers.contains("NumberLong") || numbers.contains("not standard JSON"),
        "{numbers}"
    );
}

#[test]
fn json_objects_extended_json_is_ordinary_json() {
    let out = run_objects(&[r#"{"_id":{"$oid":"507f1f77bcf86cd799439011"},"n":1}"#]);
    let v: serde_json::Value = serde_json::from_str(&out[0]).unwrap();
    assert_eq!(v["_id"]["$oid"], "507f1f77bcf86cd799439011");
    assert_eq!(v["n"], 1);
}

#[test]
fn json_objects_take_1_does_not_drain_later_malformed() {
    let written = Rc::new(Cell::new(0u32));
    let count = Rc::clone(&written);
    let collected = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new();
    let src = b.add_stage(
        "src",
        Box::new(move |ctx: &mut StageCtx| {
            let recs = [
                r#"{"title":"A"}"#,
                r#"{"title":"B"}"#,
                r#"{ "_id": ObjectId("507f1f77bcf86cd799439011"), "title": "late" }"#,
            ];
            for rec in recs {
                if ctx.write(Record::from(rec)).is_err() {
                    break;
                }
                count.set(count.get() + 1);
            }
        }),
    );
    let json = b.add_stage(
        "JSON",
        StageRegistry::default()
            .create("JSON", vec!["OBJECTS".into()])
            .expect("JSON"),
    );
    let take = b.add_stage(
        "TAKE",
        StageRegistry::default()
            .create("TAKE", vec!["1".into()])
            .expect("TAKE"),
    );
    let sink_p = b.add_stage("sink", sink(Rc::clone(&collected)));
    b.connect_primary(src, json);
    b.connect_primary(json, take);
    b.connect_primary(take, sink_p);
    b.run().unwrap();
    assert_eq!(
        collected.borrow().clone(),
        vec![r#"{"title":"A"}"#.to_string()]
    );
    assert!(
        written.get() < 3,
        "json objects must not drain remaining input after take 1; producer wrote {}",
        written.get()
    );
}

#[test]
fn json_objects_without_take_still_sees_later_mongo_error() {
    let err = err_objects(&[
        r#"{"title":"A"}"#,
        r#"{ "_id": ObjectId("507f1f77bcf86cd799439011") }"#,
    ]);
    assert!(
        err.contains("ObjectId") || err.contains("not standard JSON"),
        "{err}"
    );
}

#[test]
fn json_objects_operands_and_jsonl_lines() {
    let err = err_of("literal {\"a\":1} | json objects extra | hole");
    assert!(err.contains("OBJECTS takes no operands"), "{err}");
    let out = run_objects(&[
        r#"{"branch":"Downtown"}"#,
        r#"{"branch":"Harbor"}"#,
        r#"{"branch":"Campus"}"#,
    ]);
    assert_eq!(out.len(), 3);
    assert_eq!(out[1], r#"{"branch":"Harbor"}"#);
}

#[test]
fn change_after_cached_json_is_visible_to_field_locate() {
    let hit = run_spec_collect(
        r#"literal {"category":"C","flag":false} | json add $x = 1 | change $category /C/X/ | locate $category /X/"#,
    );
    assert_eq!(hit.len(), 1, "{hit:?}");
    assert!(hit[0].contains(r#""category":"X""#), "{}", hit[0]);
    let miss = run_spec_collect(
        r#"literal {"category":"C","flag":false} | json add $x = 1 | change $category /C/X/ | locate $category /C/"#,
    );
    assert!(miss.is_empty(), "{miss:?}");
}

#[test]
fn spec_after_cached_json_is_visible_to_field_locate() {
    let hit = run_spec_collect(
        r#"literal {"category":"C"} | json add $x = 1 | spec /{"category":"Z"}/ 1 | locate $category /Z/"#,
    );
    assert_eq!(hit.len(), 1, "{hit:?}");
    assert_eq!(hit[0], r#"{"category":"Z"}"#);
    let miss = run_spec_collect(
        r#"literal {"category":"C"} | json add $x = 1 | spec /{"category":"Z"}/ 1 | locate $category /C/"#,
    );
    assert!(miss.is_empty(), "{miss:?}");
}

#[test]
fn copy_after_cached_json_still_locates_field() {
    let out = run_spec_collect(
        r#"literal {"category":"C"} | json add $x = 1 | copy | locate $category /C/"#,
    );
    assert_eq!(out.len(), 1, "{out:?}");
}

#[test]
fn trace_on_write_read_preview_includes_record_text() {
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut b = PipelineBuilder::new().with_trace(TraceConfig::capture(Rc::clone(&buf)));
    let src = b.add_stage("src", emit(&[r#"{"a":1}"#]));
    let loc = b.add_stage(
        "LOCATE",
        StageRegistry::default()
            .create("LOCATE", vec!["$a".into(), "/1/".into()])
            .expect("LOCATE"),
    );
    let out = Rc::new(RefCell::new(Vec::new()));
    let sink_p = b.add_stage("p", sink(Rc::clone(&out)));
    b.connect_primary(src, loc);
    b.connect_primary(loc, sink_p);
    b.run().unwrap();
    assert_eq!(*out.borrow(), vec![r#"{"a":1}"#]);
    let joined = buf.borrow().join("\n");
    assert!(
        joined.contains(r#"WRITE stream=0 len=7 {"a":1}"#)
            || joined.contains("WRITE stream=0 len=7 \"{\\\"a\\\":1}\""),
        "{joined}"
    );
    assert!(
        joined.contains("READ stream=0 len=7") && joined.contains("a"),
        "{joined}"
    );
}
