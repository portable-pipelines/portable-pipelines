# JSON-per-row records

**Audience:** people writing pipelines that carry named fields

User-facing reference (copy-and-paste examples, quoting, optional `$`): [`../json-and-fields.md`](../json-and-fields.md). Listed under Additional stages in [`../STATUS.md`](../STATUS.md) and under JSON in [`../builtins-roadmap.md`](../builtins-roadmap.md).

---

## 1. Goal

A record may be one JSON object. Built-in stages that already take an input range can then name a field (`$qty`, `$user.city`, `$books.0.title`) instead of a column. Records that are not JSON stay ordinary bytes. SPEC writes plain text, so JSON is only on the path while a later stage still wants it.

The same object shape is what CSV, PARQUET, ARROW, SQLITE, EXCEL, and GSHEETS produce and consume, and what a later SQL reader or writer would produce and consume. JSON, CSV, PARQUET, ARROW, SQLITE, EXCEL, and GSHEETS ship today.

## 2. Record model

The record is still bytes. When the bytes are a JSON object (optional surrounding blanks), `$qty` and the `JSON` / `CSV` stages treat them as fields. There is no sidecar metadata on `Record`. Stages that ignore JSON (`COPY`, `TAKE`, `FANOUT`, …) pass the same bytes through. Stages that rebuild the record (`STRIP`, `CHANGE`, `SPEC`) write new bytes and drop the object unless the new bytes are themselves JSON.

`JSON ARRAY` reads a top-level JSON array and writes one object record per element. `JSON OBJECTS` reads consecutive JSON objects (pretty-printed across records, adjacent in one record, or one object per line) and writes each complete object as soon as it closes. After either verb, the records are objects again.

`serde_json` (with `preserve_order`) parses and writes the object. That crate was added for this work so numbers, strings, nested objects, and arrays round-trip without a hand-rolled parser. Integers that fit in 64 bits stay integers. Unicode in strings is kept. Non-object records and non-JSON input are unchanged.

## 3. `$field` as an input range

`$qty`, `$a.b` (nested object keys, ASCII identifiers), and array indexes parse as one more kind of `inputRange`. SPEC, PICK, SORT, LOCATE, NLOCATE, CHANGE, COLLATE, and LOOKUP take `$field`. JSON ADD / SET expressions and JSON GET use the same paths.

**Primary index spelling** is dot plus a 0-based integer: `$books.0.title`. Brackets are also accepted, with no spaces: `$books[0].title`. Negative indexes count from the end (`$books.-1` and `$books[-1]` are the last element). Do not put spaces in the path.

| Situation | SPEC | PICK |
|---|---|---|
| Field is a JSON string | unquoted text | string compare uses that text |
| Field is a JSON number | decimal spelling (`120`, `1.5`) | numeric compare uses the number (no "not a floating-point number") |
| Field is an object or array | compact JSON | string compare uses that compact JSON |
| Field is `null` or missing | empty | the comparison does not hold (record not selected) |
| Index is out of range, or a numeric segment is applied to a value that is not an array or an object | empty (same as missing) | the comparison does not hold |
| Record is not a JSON object | stage error `record is not a JSON object` | same error |

A missing field never matches, including `!=` / `!==` / `¬=` / `¬==`. A numeric path segment is an array index when the current value is an array, and the object key of that decimal spelling when the current value is an object (`$aisles.0` and `$aisles[0]` select the key `"0"`). When the value is neither, that segment is missing (empty in SPEC, PICK comparison does not hold).

Other stages that extract a range (`SUBSTRING`, `UNIQUE`, `ZONE`, …) extract `$qty` as the same display text. A non-object record extracts as empty there (no panic). Stages that need a byte span in the original record (`INSERT`, `THREEWAY`, XLATE positions) do not get a useful column address for `$qty`. SORT orders by `$field`. LOCATE and NLOCATE search in `$field`. CHANGE substitutes in `$field`. COLLATE and LOOKUP match streams on `$field`. Missing fields are empty, and the stage warns once with the stage name, position, the field, and the keys the record does have. JSON GET still errors when the field is missing. A non-object record is `record is not a JSON object`, the same wording SPEC and PICK use. CHANGE stores a JSON string after a replacement. COLLATE and LOOKUP compare the field's SPEC display text in host byte order (a JSON number `3` and a JSON string `"3"` both compare as the bytes `3`). One range applies to both sides; two ranges are master then detail on COLLATE, and detail then reference on LOOKUP. You can still use column ranges on COLLATE and LOOKUP.

Do not write a closing `$` after the field word. `$qty$` would look like a `$...$` delimited string. `$` plus a letter or `_` is a field word, so `$qty * $amount` is three tokens, not one `$qty * $` string. `$qty-1` is the field `$qty` minus 1; `$books.-1` is the last element of `books`.

## 4. JSON stage

```text
JSON ADD $total = expr
JSON SET $qty = expr
JSON DELETE $field...
JSON KEEP $field...
JSON GET $field
JSON SPLIT $books [KEEP]
JSON COLLECT $books
JSON ARRAY
JSON OBJECTS
```

Write `$field` on JSON subcommand operands (ADD/SET target, DELETE, KEEP, GET, SPLIT, COLLECT). The `$` may be left off there. A path may be `$user.city` or `$books.0.title`. SPEC, PICK, and ADD/SET expressions still require `$qty`. ADD fails if the leaf exists. SET creates or replaces. SET / ADD do not grow arrays: a missing array or an out-of-range index is an error. DELETE of a missing leaf is a no-op. DELETE of an index removes that element (later elements shift down). KEEP keeps top-level names only. GET writes the field as plain text (same display rules as SPEC) and errors if the field is missing.

### Expressions and quoted strings

Expression operands: JSON fields (`$qty`, `$books.0.title`), numbers (`3`, `1.5`), and quoted strings. Operators: `+` `-` `*` `/` on numbers; `+` concatenates when either side is a string; `|` or `||` also concatenates. In a pipeline specification, write `||` if you want a bar (the stage separator is self-escaping).

Quoted strings do **not** use `/text/` the way SPEC insert text does, except in one case below. The reliable form is a quoted string:

```text
json add $shout = $city + "!"
```

`"..."` and `'...'` work, as do the other pair delimiters `%` `#` `!` `;` `,`. `/` is division when it sits after a value, so `$qty / $price` stays arithmetic. At the start of an expression, or after `+` `-` `*` `(` or concat, `/.../` is a string, so `json add $shout = $city + /!/` works too. If you write `json add $shout = $city + /!/` and the `/` is treated as division, the `!` looks like an unclosed string (`JSON: unclosed string in expression`). Prefer `"!"` when in doubt.

### JSON SPLIT

`JSON SPLIT $books` reads one object record. The named field (a path is allowed) must be a JSON array. Each element becomes one output record:

- An object element is that object (the new record).
- Any other element (`1`, `"a"`, `null`, `true`, a nested array) is wrapped as `{"value": x}` so the record stays an object.
- An empty array writes nothing for that input record.
- A missing field is `JSON: field $books is missing` when the operand was `$books` (the message echoes the form the user wrote).
- A non-array field (including `null`) is `JSON: $books is not a JSON array` (same echo).

`JSON SPLIT $books KEEP` copies the parent object's other fields into each output record, then overlays the element. Element keys win. The array field itself is dropped from the copy so each child does not carry the whole array. For a scalar element, `value` is the element; if the parent already had `value`, the element wins.

SPLIT writes one record per element, in array order, then reads the next input record. It does not hold the rest of the stream.

### JSON COLLECT

`JSON COLLECT $books` is the small inverse of SPLIT for object elements. It reads every remaining object record, holds them, and writes one record `{"books":[...]}`. Empty input writes `{"books":[]}`. Non-object input is an error. The whole collection is held in memory. There is no count operand and no "undo KEEP": scalar elements that SPLIT wrapped as `{"value": x}` stay wrapped inside the collected array.

COLLECT does not write a top-level JSON array. Use it when a later stage still wants an object record with a named field.

### JSON ARRAY

`JSON ARRAY` reads input that is one JSON array (a single record, or pretty-printed over many records from `<`). It gathers records, joining them with a newline, until the top-level array closes, then writes one object record per element. The same wrap rule as SPLIT applies: object elements become records; anything else is `{"value": x}`. Nested arrays of arrays do not panic and are not flattened (`[[1],[2]]` yields two records each with a `value` array). An empty array writes nothing. Input that is not an array (a JSON object, a primitive, or plain text) is `JSON: input is not a JSON array`. Invalid JSON and an unclosed array at end of file are errors.

The whole array document is held in memory. There is no size cap. Several complete arrays in one stream are each expanded in order. Trailing blanks after the last array are ignored.

### JSON OBJECTS

`JSON OBJECTS` is a sibling of `JSON ARRAY`, not a separate stage verb and not `JSON STREAM`. The JSON stage already uses one verb plus a subcommand (`ARRAY` unpacks one array document). `OBJECTS` unpacks a stream of consecutive object documents. `STREAM` would collide with the existing meaning of a pipeline stream (primary, secondary, and named identifiers).

Input is a sequence of JSON objects. Records from `<` are joined with a newline so a pretty-printed object can span lines. Several complete objects in one record are each emitted in order. Only objects are accepted: a top-level array is an error that names `json array`; a JSON primitive or other non-object text is an error. Surrounding blanks and blanks between objects are ignored. Each output record is compact JSON from `serde_json` (the same spelling as the other JSON subcommands). Empty or whitespace-only input writes nothing.

The scanner keeps the current incomplete object and its brace/string state. It does not accumulate the rest of the file, and it does not rescan bytes it has already seen. When a downstream stage shorts the output (`take 10`), OBJECTS yields so that short can land, then stops without parsing leftover input.

MongoDB shell constructors (`ObjectId(...)`, `ISODate(...)`, `NumberLong(...)`, `NumberInt(...)`) are not JSON and are not rewritten. The error says so and points at JSON or Extended JSON. Extended JSON objects such as `{"$oid":"..."}` are ordinary JSON.

Non-JSON input to ADD / SET / DELETE / KEEP / GET / SPLIT / COLLECT is `JSON: record is not a JSON object` (no panic). `JSON ARRAY` is the verb that accepts a top-level array. `JSON OBJECTS` is the verb that accepts consecutive objects.

## 5. CSV stage

```text
CSV
CSV STRINGS
CSV WRITE
```

The reader takes CSV text records. The first row is the header. Later rows become one JSON object each. RFC 4180 quoting: a field may be wrapped in `"`, a quote inside a quoted field is `""`, and a quoted comma stays one field. If a quoted field is still open at the end of an input record, the reader reads more records and joins them with a newline. That is how a quoted newline survives `<` (one record per line). An unclosed quote at end of file is an error.

**Number rule.** After unquoting, a field is a JSON number when the whole field is an optional `+` or `-`, then either `0` or `[1-9][0-9]*`, then an optional `.` with one or more digits, then an optional `e`/`E` exponent. `007`, empty, and fields with blanks stay strings. Integers that fit in 64 bits stay JSON integers. Other matching fields become JSON floats. `CSV STRINGS` stores every field as a string. In JSON ADD / SET expressions, a string stays a string: `+` concatenates; `*` `/` `-` are an error (`read without STRINGS, or use a number`).

`CSV WRITE` reads JSON objects. The first object's keys (insertion order) are the header. Later objects use those keys; a missing key is empty; extra keys are ignored. Fields that contain a comma, quote, CR, LF, or a leading or trailing blank are quoted.

## 5a. PARQUET stage

```text
PARQUET path [$column ...]
PARQUET WRITE path [SNAPPY|ZSTD|GZIP|LZ4|UNCOMPRESSED]
```

The reader opens a Parquet file, or a folder of part files, and writes one JSON object per row. It must be first. Optional `$column` names keep those columns. A Spark output folder is read directly: every `*.parquet` file in sorted path order, Hive partition folders become fields, and `_SUCCESS` / `*.crc` / `_` / `.` names are skipped. The writer reads JSON objects and writes a Parquet file. It must not be first. It copies records through when its output is connected. SNAPPY is the default codec. The schema is the first object's keys; each field's type is the first non-null value. Extra keys are ignored. Integer and float in one field become float before the first row group is written. Other type mismatches fail the stage.

## 5b. ARROW stage

```text
ARROW path [$column ...]
ARROW WRITE path [LZ4|ZSTD|UNCOMPRESSED] [STREAM]
```

The reader opens an Arrow IPC file or stream, or a folder of part files, and writes one JSON object per row. It must be first. Format is detected from the bytes (IPC file including Feather v2, or IPC stream). Optional `$column` names keep those columns. A folder is every `*.arrow`, `*.feather`, and `*.ipc` file in sorted path order, Hive partition folders become fields, and `_SUCCESS` / `*.crc` / `_` / `.` names are skipped. The writer reads JSON objects and writes an Arrow IPC file (or STREAM). It must not be first. It copies records through when its output is connected. Uncompressed IPC file format is the default. Schema inference matches PARQUET WRITE.

## 5c. SQLITE stage

```text
SQLITE path table
SQLITE path /SELECT .../
SQLITE WRITE path table [APPEND|REPLACE]
```

The reader opens a SQLite file read-only and writes one JSON object per row. It must be first. A bare table name selects every row. A delimited string is SQL. The writer reads JSON objects and inserts them into a table. It must not be first. It copies records through when its output is connected. APPEND is the default; REPLACE drops and recreates the table. Schema inference matches PARQUET WRITE for extra keys, missing keys, and integer/float widening. Booleans become INTEGER 0 or 1. Nested arrays and objects become TEXT.

## 5d. EXCEL stage

```text
EXCEL path [SHEET sheet] [RANGE A1:Z99] [NOHEADERS]
EXCEL WRITE path [SHEET name]
```

The reader opens a workbook and writes one JSON object per row. It must be first. SHEET is an exact worksheet name, or a 1-based index when that token is not also a sheet name. RANGE is an A1 cell range. The first row is the header unless NOHEADERS (`col1`, `col2`, …). The writer reads JSON objects and writes an `.xlsx` file. It must not be first. It copies records through when its output is connected. Sheet1 is the default. Column order is first-seen field order across incoming records. Nested arrays and objects become compact JSON strings.

## 5e. GSHEETS stage

```text
GSHEETS url-or-id [SHEET sheet] [RANGE A1:Z99] [NOHEADERS] [TOKEN ENV variable] [KEYFILE path]
GSHEETS WRITE url-or-id [SHEET sheet] [RANGE A1:Z99] [APPEND|REPLACE] [TOKEN ENV variable] [KEYFILE path]
```

The reader fetches a Google spreadsheet and writes one JSON object per row. It must be first. A public sheet (Anyone with the link can view) uses the CSV export and needs no credentials. TOKEN ENV or KEYFILE (or `GOOGLE_SHEETS_TOKEN` / `GOOGLE_APPLICATION_CREDENTIALS`) is required for a private sheet and for WRITE. Credentials go to Google or `PIPE_GSHEETS_API_BASE`, not to a host taken from the spreadsheet URL. Header handling matches EXCEL. Authenticated reads use Sheets API v4 `UNFORMATTED_VALUE`. The writer reads JSON objects and writes them with `valueInputOption=RAW`. REPLACE is the default. WRITE must not be first. It copies records through when its output is connected.

## 6. What this increment leaves out

- A JSON Lines file driver as its own stage (one object per line is already a record after `<`; consecutive objects that span lines or sit adjacent in one record use `JSON OBJECTS`; `JSON ARRAY` is for one array document)
- Writing a top-level JSON array (COLLECT wraps the array in an object field)
- Auto-growing arrays on SET / ADD
- writing `.xls` / `.ods`, or appending to an existing workbook
- A sidecar on `Record` (REXX/Python still see bytes)
- `$["odd key"]` and non-identifier field names in `$` refs (CSV headers that are not identifiers need a later syntax)

## 7. Tests

Unit tests live in `crates/pipe-stages/src/json_row.rs`, `json_scan.rs`, `csv_stage.rs`, `input_range.rs`, and `crates/pipe-parser` (`$qty` and `$books[0].title` are words). Conformance tests are `crates/pipe-stages/tests/json_csv.rs`. Fixture cases are `tests/pipelines/json-csv.pipefix`. A release-build comparison with a reconstructed Python stage (not John's `json_objects.py`) lives in `scripts/bench-json-objects/`.
