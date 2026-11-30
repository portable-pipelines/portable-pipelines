//! UNTAG, HTMLDECODE, HTMLENCODE, and HTMLTABLE through the dispatcher.

use std::cell::RefCell;
use std::rc::Rc;

use pipe_core::{PipelineBuilder, Record, StageCtx};
use pipe_parser::parse_pipeline;
use pipe_stages::StageRegistry;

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

fn run_verb(verb: &str, records: &[&str], args: &[&str]) -> Vec<String> {
    let reg = StageRegistry::default();
    let out = Rc::new(RefCell::new(Vec::new()));
    let sink_out = Rc::clone(&out);
    let mut b = PipelineBuilder::new();
    let src = b.add_stage("src", emit(records));
    let stage = b.add_stage(
        verb,
        reg.create(verb, args.iter().map(|a| (*a).to_string()).collect())
            .unwrap(),
    );
    let snk = b.add_stage("sink", {
        Box::new(move |ctx: &mut StageCtx| {
            while let Ok(Some(r)) = ctx.read() {
                sink_out.borrow_mut().push(r.to_string_lossy());
            }
        })
    });
    b.connect_primary(src, stage);
    b.connect_primary(stage, snk);
    b.run().unwrap();
    let result = out.borrow().clone();
    result
}

#[test]
fn untag_nested_quoted_comment_script_style() {
    assert_eq!(
        run_verb(
            "UNTAG",
            &[
                r#"<p class="x">Hello <b>world</b></p><!-- c --><script>x</script><style>y</style>z"#
            ],
            &[]
        ),
        vec!["Hello worldz"]
    );
}

#[test]
fn untag_quoted_greater_than_and_blank() {
    assert_eq!(
        run_verb("UNTAG", &[r#"<div title="a>b">quoted</div>"#], &[]),
        vec!["quoted"]
    );
    assert_eq!(
        run_verb("UNTAG", &["<td>a</td><td>b</td>"], &["BLANK"]),
        vec![" a  b "]
    );
}

#[test]
fn untag_spans_tags_comments_and_script() {
    assert_eq!(
        run_verb("UNTAG", &[r#"<div title="a>"#, r#"b">hello</div>"#], &[]),
        vec!["", "hello"]
    );
    assert_eq!(
        run_verb("UNTAG", &["<!-- hide", " me -->keep"], &[]),
        vec!["", "keep"]
    );
    assert_eq!(
        run_verb("UNTAG", &["<script>al", "ert(1)</script>ok"], &[]),
        vec!["", "ok"]
    );
}

#[test]
fn decode_named_decimal_hex_unknown_and_blank() {
    assert_eq!(
        run_verb(
            "HTMLDECODE",
            &["&amp;&lt;&gt;&quot;&apos; &#160; &#xA0; &copy; &notanentity;"],
            &[]
        ),
        vec!["&<>\"' \u{A0} \u{A0} © &notanentity;"]
    );
    assert_eq!(
        run_verb("HTMLDECODE", &["&nbsp;X&#160;Y"], &["BLANK"]),
        vec![" X Y"]
    );
}

#[test]
fn encode_and_round_trip() {
    let original = "Fish & chips <tag> \"quotes\" 'apos'";
    let encoded = run_verb("HTMLENCODE", &[original], &[]);
    assert_eq!(
        encoded,
        vec!["Fish &amp; chips &lt;tag&gt; &quot;quotes&quot; &apos;apos&apos;"]
    );
    assert_eq!(run_verb("HTMLDECODE", &[&encoded[0]], &[]), vec![original]);
}

#[test]
fn wikipedia_style_pipe_parses() {
    parse_pipeline(
        "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | untag | htmldecode blank | console",
    )
    .expect("parse");
}

#[test]
fn unknown_stage_still_not_untab() {
    let reg = StageRegistry::default();
    assert!(reg.contains("UNTAG"));
    assert!(reg.contains("UNTAB"));
    assert_eq!(reg.canonical_name("UNTAG"), Some("UNTAG"));
    assert_eq!(reg.canonical_name("UNTAB"), Some("UNTAB"));
    assert_eq!(reg.canonical_name("UNTA"), None);
}

#[test]
fn htmltable_first_nth_containing_and_all() {
    let html = concat!(
        "<table><caption>Nordic</caption><tr><td>Oslo</td><td>Norway</td></tr></table>",
        "<table><caption>Other</caption><tr><td>Leeds</td><td>United Kingdom</td></tr></table>",
    );
    assert_eq!(run_verb("HTMLTABLE", &[html], &[]), vec!["Oslo\tNorway"]);
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["2"]),
        vec!["Leeds\tUnited Kingdom"]
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["CONTAINING", "/Other/"]),
        vec!["Leeds\tUnited Kingdom"]
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["ALL"]),
        vec!["Oslo\tNorway", "", "Leeds\tUnited Kingdom"]
    );
}

#[test]
fn htmltable_th_td_noheader_nested_tags_br_entities_footnotes() {
    let html = concat!(
        "<table><thead><tr><th>City</th><th>Land</th></tr></thead>",
        "<tr><td><a href=\"/x\">Oslo</a><sup class=\"reference\"><a>[1]</a></sup></td>",
        "<td>Nor&nbsp;way<br>north</td></tr></table>",
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &[]),
        vec!["City\tLand", "Oslo\tNor way north"]
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["NOHEADER"]),
        vec!["Oslo\tNor way north"]
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["REFERENCES"]),
        vec!["City\tLand", "Oslo[1]\tNor way north"]
    );
}

#[test]
fn htmltable_colspan_nested_table_and_spanning_records() {
    let html = "<table><tr><td colspan=\"2\">wide</td></tr><tr><td>a</td><td>b</td></tr>\
                <tr><td>outer<table><tr><td>inner</td></tr></table></td><td>side</td></tr></table>";
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &[]),
        vec!["wide\t", "a\tb", "outer\tside"]
    );
    assert_eq!(run_verb("HTMLTABLE", &[html], &["2"]), vec!["inner"]);
    assert_eq!(
        run_verb(
            "HTMLTABLE",
            &["<table><tr><td>Os", "lo</td></tr></table>"],
            &[]
        ),
        vec!["Os lo"]
    );
}

#[test]
fn htmltable_separator_and_csv() {
    let html = "<table><tr><td>Ann</td><td>x,y</td></tr></table>";
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["SEPARATOR", "@"]),
        vec!["Ann@x,y"]
    );
    assert_eq!(
        run_verb("HTMLTABLE", &[html], &["CSV"]),
        vec!["Ann,\"x,y\""]
    );
}

#[test]
fn htmltable_wikipedia_style_pipe_parses() {
    parse_pipeline(
        "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | htmltable | console",
    )
    .expect("parse");
}
