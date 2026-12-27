//! Operand checkers for the GUI. They parse operands without running a stage.
//!
//! A missing checker is `None` (no squiggle). REXX and Python stages are
//! never checked.

use pipe_parser::operands_for_stage;

use crate::builtins::{check_change, check_console_read, check_count, check_ends, check_locate};
use crate::file_io::file_path;
use crate::registry::StageRegistry;
use crate::spec::check_spec;
use crate::topology::is_language_stage_verb;

const FILE_VERBS: &[&str] = &[
    "<",
    ">",
    ">>",
    "DISK",
    "FILEBACK",
    "DISKBACK",
    "FILERAND",
    "DISKRAND",
    "FILEFAST",
    "DISKFAST",
    "FILESLOW",
    "DISKSLOW",
    "FILEUPDATE",
    "DISKUPDATE",
];

/// Check operands without running the stage.
///
/// `None` means this verb has no checker yet (or is a language stage).
/// `Some(Ok(()))` means the operands parsed. `Some(Err(message))` is shown
/// with the same squiggle as a Source parse error.
pub fn check_stage_operands(verb: &str, raw: &str) -> Option<Result<(), String>> {
    if is_language_stage_verb(verb) {
        return None;
    }
    let registry = StageRegistry::default();
    let canonical = registry
        .canonical_name(verb)
        .map(|s| s.to_string())
        .unwrap_or_else(|| verb.to_ascii_uppercase());
    let args = operands_for_stage(verb, raw);
    match canonical.as_str() {
        "LITERAL" | "STRLITERAL" => Some(Ok(())),
        "LOCATE" | "NLOCATE" | "NOTLOCATE" => Some(check_locate(&args)),
        "TAKE" | "DROP" => Some(check_ends(&args)),
        "CHANGE" => Some(check_change(&args)),
        "COUNT" => Some(check_count(&args)),
        "CONSOLE" | "TERMINAL" => Some(check_console(&args)),
        "SPEC" | "SPECS" => Some(check_spec(&args)),
        name if FILE_VERBS.contains(&name) => Some(file_path(&args, name).map(|_| ())),
        #[cfg(feature = "http")]
        "HTTP" => Some(crate::http_stage::check_http(&args)),
        #[cfg(feature = "llm")]
        "LLM" => Some(crate::llm_stage::check_llm(&args)),
        #[cfg(feature = "parquet")]
        "PARQUET" => Some(crate::parquet_stage::check_parquet(&args)),
        #[cfg(feature = "arrow")]
        "ARROW" => Some(crate::arrow_stage::check_arrow(&args)),
        #[cfg(feature = "sqlite")]
        "SQLITE" => Some(crate::sqlite_stage::check_sqlite(&args)),
        #[cfg(feature = "excel")]
        "EXCEL" => Some(crate::excel_stage::check_excel(&args)),
        #[cfg(feature = "gsheets")]
        "GSHEETS" => Some(crate::gsheets_stage::check_gsheets(&args)),
        "UNTAG" => Some(crate::html::check_untag(&args)),
        "HTMLDECODE" => Some(crate::html::check_htmldecode(&args)),
        "HTMLENCODE" => Some(crate::html::check_htmlencode(&args)),
        "HTMLTABLE" => Some(crate::htmltable::check_htmltable(&args)),
        _ => None,
    }
}

fn check_console(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Ok(());
    }
    check_console_read(args).map_err(rewrite_console_error)
}

fn rewrite_console_error(msg: String) -> String {
    msg.replace(
        " is CMS-specific and is not implemented",
        " is not implemented",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(verb: &str, raw: &str) {
        match check_stage_operands(verb, raw) {
            Some(Ok(())) => {}
            other => panic!("{verb} {raw:?} expected Ok, got {other:?}"),
        }
    }

    fn err_contains(verb: &str, raw: &str, needle: &str) {
        match check_stage_operands(verb, raw) {
            Some(Err(msg)) => assert!(
                msg.to_ascii_lowercase()
                    .contains(&needle.to_ascii_lowercase()),
                "{verb} {raw:?} error {msg:?} missing {needle:?}"
            ),
            other => panic!("{verb} {raw:?} expected Err({needle}), got {other:?}"),
        }
    }

    #[test]
    fn first_batch_accepts_valid_operands() {
        ok("LITERAL", "hello world");
        ok("literal", "");
        ok("LOCATE", "/ap/");
        ok("NLOCATE", "ANYCASE /x/");
        ok("NOTLOCATE", "");
        ok("TAKE", "2");
        ok("DROP", "LAST 1");
        ok("CHANGE", "/a/b/");
        ok("COUNT", "LINES");
        ok("CONSOLE", "");
        ok("CONSOLE", "NOEOF");
        ok("TERMINAL", "EOF /./");
        ok("SPEC", "1-* 1");
        ok("SPECS", "1-* 1");
        ok("<", "notes.txt");
        ok("DISK", "C:\\temp\\a.txt");
        ok(">", "out.txt");
        ok(">>", "log.txt");
        ok("FILEFAST", "data.csv");
    }

    #[test]
    fn first_batch_rejects_bad_operands() {
        err_contains("LOCATE", "/ap/ extra", "unexpected");
        err_contains("TAKE", "BYTES", "not implemented");
        err_contains("DROP", "nope", "unrecognized");
        err_contains("CHANGE", "", "change string");
        err_contains("COUNT", "", "requires at least one");
        err_contains("COUNT", "BANANAS", "unrecognized");
        err_contains("CONSOLE", "ZOOM", "unrecognized");
        err_contains("SPEC", "", "specification");
        err_contains("<", "", "path is required");
        err_contains("DISK", "", "path is required");
        err_contains(">", "", "path is required");
    }

    #[test]
    fn html_text_operands() {
        ok("UNTAG", "");
        ok("UNTAG", "BLANK");
        ok("untag", "blank");
        ok("HTMLDECODE", "");
        ok("HTMLDECODE", "BLANK");
        ok("HTMLENCODE", "");
        err_contains("UNTAG", "SPACE", "unrecognized");
        err_contains("UNTAG", "BLANK extra", "unrecognized");
        err_contains("HTMLDECODE", "nope", "unrecognized");
        err_contains("HTMLENCODE", "BLANK", "unexpected");
        ok("HTMLTABLE", "");
        ok("HTMLTABLE", "2 CONTAINING /Rank/ NOHEADER CSV");
        ok("htmltable", "all containing /City/ separator @");
        ok("HTMLTABLE", "TAB");
        err_contains("HTMLTABLE", "0", "1 or larger");
        err_contains("HTMLTABLE", "CSV TAB", "cannot be combined");
        err_contains("HTMLTABLE", "nope", "unrecognized");
    }

    #[cfg(feature = "parquet")]
    #[test]
    fn parquet_operands() {
        ok("PARQUET", "orders.parquet");
        ok("PARQUET", "orders.parquet $customer $amount");
        ok("parquet", "\"my file.parquet\" $qty");
        ok("PARQUET", "/tmp/x.parquet region");
        ok("PARQUET", "write out.parquet");
        ok("PARQUET", "WRITE out.parquet SNAPPY");
        ok("parquet", "write /tmp/x.parquet gzip");
        ok("PARQUET", "write out.parquet LZ4");
        ok("PARQUET", "write out.parquet UNCOMPRESSED");
        err_contains("PARQUET", "", "path is required");
        err_contains("PARQUET", "orders.parquet $books.0.title", "top-level");
        err_contains("PARQUET", "orders.parquet 123", "not a field name");
        err_contains("PARQUET", "write", "path");
        err_contains("PARQUET", "write out.parquet BROTLI", "compression");
        err_contains("PARQUET", "write out.parquet SNAPPY extra", "unrecognized");
    }

    #[cfg(feature = "arrow")]
    #[test]
    fn arrow_operands() {
        ok("ARROW", "orders.arrow");
        ok("ARROW", "orders.arrow $customer $amount");
        ok("arrow", "\"my file.arrow\" $qty");
        ok("ARROW", "/tmp/x.feather region");
        ok("ARROW", "write out.arrow");
        ok("ARROW", "WRITE out.arrow LZ4");
        ok("arrow", "write /tmp/x.arrow zstd");
        ok("ARROW", "write out.arrow UNCOMPRESSED");
        ok("ARROW", "write out.arrows STREAM");
        ok("ARROW", "write out.arrow LZ4 STREAM");
        ok("ARROW", "write out.arrow STREAM ZSTD");
        err_contains("ARROW", "", "path is required");
        err_contains("ARROW", "orders.arrow $books.0.title", "top-level");
        err_contains("ARROW", "orders.arrow 123", "not a field name");
        err_contains("ARROW", "write", "path");
        err_contains("ARROW", "write out.arrow SNAPPY", "unrecognized");
        err_contains("ARROW", "write out.arrow LZ4 extra", "unrecognized");
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn sqlite_operands() {
        ok("SQLITE", "orders.db orders");
        ok("SQLITE", "/tmp/orders.db orders");
        ok(
            "SQLITE",
            "orders.db /SELECT customer, amount FROM orders WHERE region = 'East'/",
        );
        ok(
            "sqlite",
            "orders.db #SELECT region, SUM(amount) AS total FROM orders GROUP BY region#",
        );
        ok("SQLITE", "write out.db orders");
        ok("SQLITE", "WRITE out.db orders APPEND");
        ok("sqlite", "write /tmp/out.db orders replace");
        err_contains("SQLITE", "", "path is required");
        err_contains("SQLITE", "orders.db", "table name or SQL query");
        err_contains("SQLITE", "write", "path");
        err_contains("SQLITE", "write out.db", "table");
        err_contains("SQLITE", "write out.db orders SNAPPY", "APPEND or REPLACE");
        err_contains("SQLITE", "write out.db orders APPEND extra", "unrecognized");
    }

    #[cfg(feature = "excel")]
    #[test]
    fn excel_operands() {
        ok("EXCEL", "orders.xlsx");
        ok("EXCEL", "orders.xlsx SHEET orders");
        ok("EXCEL", "/tmp/x.xlsx SHEET 1 RANGE A1:C10 NOHEADERS");
        ok("excel", "\"my file.xlsx\" sheet west");
        ok("EXCEL", "write out.xlsx");
        ok("EXCEL", "WRITE out.xlsx SHEET orders");
        ok("excel", "write /tmp/x.xlsx sheet west");
        err_contains("EXCEL", "", "path is required");
        err_contains("EXCEL", "orders.xlsx extra", "unrecognized");
        err_contains("EXCEL", "orders.xlsx SHEET", "SHEET needs");
        err_contains("EXCEL", "orders.xlsx RANGE", "RANGE needs");
        err_contains("EXCEL", "orders.xlsx RANGE nope", "invalid RANGE");
        err_contains("EXCEL", "write", "path");
        err_contains("EXCEL", "write out.xlsx SNAPPY", "unrecognized");
        err_contains("EXCEL", "write out.xlsx SHEET", "SHEET needs");
    }

    #[cfg(feature = "gsheets")]
    #[test]
    fn gsheets_operands() {
        ok("GSHEETS", "1abcDEF");
        ok(
            "GSHEETS",
            "https://docs.google.com/spreadsheets/d/1abcDEF/edit#gid=1",
        );
        ok("GSHEETS", "1abc SHEET orders RANGE A1:C10 NOHEADERS");
        ok("gsheets", "1abc token env MY_TOKEN");
        ok("GSHEETS", "1abc KEYFILE /tmp/key.json");
        ok("GSHEETS", "write 1abc");
        ok("GSHEETS", "WRITE 1abc SHEET orders APPEND");
        ok("gsheets", "write 1abc replace token env MY_TOKEN");
        err_contains("GSHEETS", "", "spreadsheet URL or ID is required");
        err_contains("GSHEETS", "1abc extra", "unrecognized");
        err_contains("GSHEETS", "1abc SHEET", "SHEET needs");
        err_contains("GSHEETS", "1abc RANGE", "RANGE needs");
        err_contains("GSHEETS", "1abc RANGE nope", "invalid RANGE");
        err_contains("GSHEETS", "1abc TOKEN secret", "TOKEN ENV");
        err_contains("GSHEETS", "write", "URL or ID");
        err_contains("GSHEETS", "write 1abc SNAPPY", "unrecognized");
        err_contains("GSHEETS", "write 1abc SHEET", "SHEET needs");
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_operands() {
        ok("HTTP", "get https://example.com/");
        ok(
            "HTTP",
            "GET https://example.com/ json into $weather timeout 5",
        );
        ok(
            "HTTP",
            "post https://example.com/api bearer env TOKEN retry 2",
        );
        ok("HTTP", "delete https://example.com/item/1 write");
        err_contains("HTTP", "delete https://example.com/item/1", "WRITE");
        err_contains(
            "HTTP",
            "get https://example.com/ header Authorization secret",
            "ENV",
        );
        err_contains("HTTP", "auth azure", "AUTH AZURE");
    }

    #[cfg(feature = "llm")]
    #[test]
    fn llm_operands() {
        ok("LLM", "ollama:llama3.2 /hello/");
        ok("LLM", "openai:gpt-4o-mini /hi/ json");
        ok("LLM", "openrouter:anthropic/claude-sonnet-4 /hi/");
        ok(
            "LLM",
            "openrouter:meta-llama/llama-3.3-70b-instruct:free /hi/",
        );
        ok(
            "LLM",
            "azure:my-deployment /Rate {$review_text}/ into $sentiment",
        );
        ok(
            "llm",
            "ollama:llama3.2:latest /hello/ system /Be brief/ parallel 2 limit 10",
        );
        ok(
            "LLM",
            "openai:gpt-4o-mini /hi/ key env MY_KEY endpoint http://127.0.0.1:11434/v1",
        );
        ok("LLM", "openai:gpt-4o-mini /hi/ token env MY_KEY");
        err_contains("LLM", "", "provider:model");
        err_contains("LLM", "ollama:llama3.2", "delimited prompt");
        err_contains("LLM", "ollama:llama3.2 json", "delimited prompt");
        err_contains("LLM", "acme:model /hi/", "unknown provider");
        err_contains("LLM", "openai:gpt-4o-mini /hi/ key sk-secret", "KEY ENV");
        err_contains(
            "LLM",
            "openai:gpt-4o-mini /hi/ token sk-secret",
            "TOKEN ENV",
        );
        err_contains("LLM", "openai:gpt-4o-mini /hi/ into", "INTO requires");
        err_contains("LLM", "openai:gpt-4o-mini /hi/ limit 0", "positive");
    }

    #[test]
    fn console_unimplemented_keyword_does_not_mention_cms() {
        match check_stage_operands("CONSOLE", "ASYNCHRONOUSLY") {
            Some(Err(msg)) => {
                let low = msg.to_ascii_lowercase();
                assert!(low.contains("not implemented"), "{msg}");
                assert!(!low.contains("cms"), "{msg}");
                assert!(!low.contains("ibm"), "{msg}");
            }
            other => panic!("expected error, got {other:?}"),
        }
    }

    #[test]
    fn language_stages_are_never_checked() {
        assert!(check_stage_operands("upper.py", "owner").is_none());
        assert!(check_stage_operands("script.rexx", "arg").is_none());
        assert!(check_stage_operands("REXX", "arg").is_none());
        assert!(check_stage_operands("thing.rex", "").is_none());
    }

    #[test]
    fn stages_without_a_checker_are_silent() {
        assert!(check_stage_operands("SORT", "1").is_none());
        assert!(check_stage_operands("HOLE", "").is_none());
        assert!(check_stage_operands("BUFFER", "nope").is_none());
        assert!(check_stage_operands("NOTASTAGE", "/x/").is_none());
    }

    #[test]
    fn abbreviations_use_the_canonical_checker() {
        ok("CONS", "NOEOF");
        err_contains("locate", "/ap/ extra", "unexpected");
        ok("SPECS", "1-* 1");
    }
}
