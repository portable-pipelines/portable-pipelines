# Changelog

Notable changes to Portable Pipelines. Version numbers follow the crate
workspace version in `Cargo.toml`.

## [Unreleased]

- **Docs.** The root README now opens with a short welcome, download
  links that follow the latest release, and a worked CSV example, then
  the status and build notes.

## [0.7.0] - 2026-12-27

- **Security.** `GSHEETS` no longer sends Google credentials to a
  non-Google host named in a spreadsheet URL. Bearer tokens
  (`TOKEN ENV`, `GOOGLE_SHEETS_TOKEN`) and service-account JWTs go to
  `https://sheets.googleapis.com` and the key file's `token_uri`, or to
  `PIPE_GSHEETS_API_BASE` when that variable is set. Public
  unauthenticated CSV export is unchanged. User page:
  [docs/json-and-fields.md](docs/json-and-fields.md).

- **Security.** The shared HTTP client no longer forwards credential
  headers when a redirect leaves the original origin, including an
  HTTPS-to-HTTP downgrade. That covers `Authorization`, `Cookie`, Azure
  OpenAI's `api-key`, and headers loaded from environment variables.
  Same-origin redirects still follow and still send those headers.
  User page: [docs/outside-world.md](docs/outside-world.md).

- **Dependencies.** Lockfile-only, and only the security and yanked
  crates: `serde_json` 1.0.157 (RUSTSEC-2026-0649, 0650, 0659),
  `url` 2.5.9 (RUSTSEC-2026-0592) with `form_urlencoded` 1.2.3, yanked
  `serde` 1.0.230 (and matching `serde_core` / `serde_derive`),
  `pin-project-lite` 0.2.19, and `owned_ttf_parser` 0.25.3 with
  `ab_glyph` 0.2.33 (the older `ab_glyph` does not build against the
  unyanked parser). `calamine` 0.35, `quick-xml` 0.39.4,
  `libsqlite3-sys` 0.30.1, `zip` 7.4.0, and `rsa` 0.9 stay: the patched
  lines need Rust 1.88+ or a breaking crate bump, and the workspace
  MSRV is 1.85.

- **LLM** stage, behind the `llm` cargo feature (on by default, and
  included with `http`, `parquet`, `arrow`, `sqlite`, `excel`, and
  `gsheets` in `pipe-cli` and `pipe-gui`). The stage is
  `llm <provider>:<model> <delimited prompt>` plus optional JSON,
  INTO $field, SYSTEM, KEY ENV or TOKEN ENV, ENDPOINT, TIMEOUT, RETRY,
  PARALLEL, and LIMIT. Providers are `openai:<model>`,
  `azure:<deployment>`, `ollama:<model>`, and `openrouter:<model>`,
  split on the first colon so an Ollama tag or an OpenRouter id with
  slashes and extra colons stays on the model. All four use the
  OpenAI-compatible chat completions API. OpenAI reads `OPENAI_API_KEY`.
  Azure reads `AZURE_OPENAI_API_KEY` and `AZURE_OPENAI_ENDPOINT` (Azure
  OpenAI v1 API). Ollama defaults to `http://localhost:11434/v1` and
  needs no key. OpenRouter reads `OPENROUTER_API_KEY` and talks to
  `https://openrouter.ai/api/v1`. `ENDPOINT url` selects another
  OpenAI-compatible host and does not send `OPENAI_API_KEY`,
  `AZURE_OPENAI_API_KEY`, or `OPENROUTER_API_KEY`; pass `KEY ENV` if
  that host needs its own key. Literal keys on the command
  line are rejected. Keys never appear in errors, traces, or GUI output.
  As the first stage it makes one call and writes one record per line.
  With `json` it asks for `{"records":[...]}` so OpenAI JSON mode still
  yields one record per generated object; a bare array, a single object,
  or another single-key array wrapper are accepted too. Later in a
  pipeline it makes one call per record. `{$field}` and `{record}` fill
  the prompt; any other `{` is copied as written so a JSON example stays
  in the prompt. With no placeholder the input record is appended.
  Default middle-stage output replaces the record. `into $field` keeps
  the object and adds the reply. `json` merges object fields into the
  input. `PARALLEL n` reuses the HTTP worker pool and writes in input
  order. `LIMIT n` defaults to 1000 and counts retries; paid-for replies
  are written in order, then a further call fails rather than dropping
  those records. Failures go to the secondary output. Tests use
  `pipe-net`'s mock server. User page:
  [docs/outside-world.md](docs/outside-world.md).

- **LLM.** `openrouter:<model>` talks to OpenRouter's chat completions
  API at `https://openrouter.ai/api/v1`. The default key is
  `OPENROUTER_API_KEY`. Model IDs keep slashes and extra colons, so
  `openrouter:anthropic/claude-sonnet-4` and
  `openrouter:meta-llama/llama-3.3-70b-instruct:free` pass the model
  through unchanged. `ENDPOINT` still does not send the default
  provider key. User page:
  [docs/outside-world.md](docs/outside-world.md).

## [0.6.0] - 2026-12-26

- **GSHEETS** reader and writer, behind the `gsheets` cargo feature
  (on by default, and included with `http`, `parquet`, `arrow`,
  `sqlite`, and `excel` in `pipe-cli` and `pipe-gui`). The reader is
  `gsheets <url-or-id> [SHEET <sheet>] [RANGE <A1:Z99>] [NOHEADERS]
  [TOKEN ENV <var>] [KEYFILE <path>]`. It must be the first stage. A
  public sheet (Anyone with the link can view) is read through
  Google's CSV export with no credentials. A URL `gid=` is honoured
  on a public read when SHEET is omitted. Private reads and every
  write need `TOKEN ENV`, `KEYFILE`, `GOOGLE_SHEETS_TOKEN`, or
  `GOOGLE_APPLICATION_CREDENTIALS`. A service account JSON key is
  signed with RS256 (pure Rust) and exchanged for a bearer token.
  Literal tokens on the command line are rejected. Header handling
  matches EXCEL. Authenticated reads use Sheets API v4
  `UNFORMATTED_VALUE`. The writer is `gsheets write <url-or-id>
  [SHEET <sheet>] [RANGE <A1:Z99>] [APPEND|REPLACE] [TOKEN ENV
  <var>] [KEYFILE <path>]`. REPLACE is the default: it clears the
  range, then writes a header row plus data with
  `valueInputOption=RAW`. APPEND adds rows (`INSERT_ROWS`); an empty
  range gets a header row first. Credentials are required. WRITE must
  not be first, and it copies records through when its output is
  connected, like `>`. Nested objects and arrays become compact JSON
  strings. Missing keys and JSON null become blank cells. Tokens and
  private keys never appear in errors. Tests use `pipe-net`'s mock
  server. User page: [docs/json-and-fields.md](docs/json-and-fields.md).

- **EXCEL** reader and writer, behind the `excel` cargo feature (on
  by default, and included with `parquet`, `arrow`, and `sqlite` in
  `pipe-cli` and `pipe-gui`). The reader is `excel <path> [SHEET
  <sheet>] [RANGE <A1:Z99>] [NOHEADERS]`. It must be the first stage,
  and it opens the path itself (`calamine` auto-detects `.xlsx`,
  `.xls`, `.xlsb`, and `.ods`). SHEET is an exact worksheet name, or a
  1-based index when that token is not also a sheet name; the first
  sheet is the default. RANGE limits the cells. The first row of the
  sheet or range is the header unless NOHEADERS, which names columns
  `col1`, `col2`, and so on. Blank header cells become `colN`;
  duplicate headers keep the first name and suffix later ones `_2`,
  `_3`, and so on. Each row is one compact JSON object: integers and
  finite floats stay JSON numbers (a whole float such as `120.0`
  becomes the integer `120`; NaN and infinity become null), booleans
  stay booleans, strings stay strings, Excel dates and datetimes
  become ISO-8601 strings (`YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:SS`),
  empty cells become null, and Excel error cells such as `#DIV/0!`
  become that string. The writer is `excel write <path> [SHEET
  <name>]`. Sheet1 is the default. It must not be first, and it copies
  records through when its output is connected, like `>`. It writes
  `.xlsx` with `rust_xlsxwriter`. Column order is first-seen field
  order across incoming records. Nested objects and arrays become
  compact JSON strings. Missing keys and JSON null become blank cells.
  Zero input records still write a valid empty workbook. User page:
  [docs/json-and-fields.md](docs/json-and-fields.md).

- **SQLITE** reader and writer, behind the `sqlite` cargo feature (on
  by default, and included with `parquet` and `arrow` in `pipe-cli` and
  `pipe-gui`). The reader is `sqlite <path> <table>` or `sqlite <path>
  /SELECT .../`. It must be the first stage, and it opens the path
  itself read-only (`SQLITE_OPEN_READ_ONLY`), so a missing file is not
  created and a write statement in the reader cannot mutate the
  database. A bare table name reads every row (identifiers are quoted).
  A delimited string is SQL, so any delimiter character works. Each row
  is one compact JSON object: `INTEGER` stays a JSON integer, finite
  `REAL` stays a JSON number (NaN and infinity become null), `TEXT`
  stays a string, `BLOB` becomes Base64, and `NULL` stays null. The
  writer is `sqlite write <path> <table> [APPEND|REPLACE]`. APPEND is
  the default. It must not be first, and it copies records through when
  its output is connected, like `>`. The database file and table are
  created when missing. REPLACE drops and recreates the table. Schema
  comes from the first object's keys; extra keys are ignored; missing
  keys are SQL NULL. Integer and float in one field become REAL.
  Booleans become INTEGER 0 or 1. Nested arrays and objects become TEXT
  (compact JSON). Bundled `rusqlite` (no separate SQLite install). User
  page: [docs/json-and-fields.md](docs/json-and-fields.md).

- **ARROW** reader and writer, behind the `arrow` cargo feature (on
  by default, and included with `parquet` in `pipe-cli` and `pipe-gui`).
  The reader is `arrow <path> [$column ...]`. It must be the first stage,
  and it opens the path itself: one Arrow IPC file (`.arrow`, Feather v2
  `.feather`) or IPC stream (`.arrows`), detected from the bytes, or a
  folder of `*.arrow` / `*.feather` / `*.ipc` part files (Hive
  partitions, skip `_SUCCESS` / `*.crc` / `_` / `.` names). Each row is
  one compact JSON object, so `$field` paths work in SPEC, PICK, SORT,
  LOOKUP, and the rest. An optional list of `$column` names selects
  columns; a selected column that is missing is null. Value mapping
  matches PARQUET. The writer is `arrow write <path>
  [LZ4|ZSTD|UNCOMPRESSED] [STREAM]`. Uncompressed IPC file format is
  the default. `STREAM` and a codec may appear in either order. It must
  not be first, and it copies records through when its output is
  connected, like `>`. Schema inference, numeric widening, extra keys,
  and type-mismatch messages match `parquet write`. Official
  `arrow-ipc` crate 59.3.x (lz4 and zstd; not 60.x). User page:
  [docs/json-and-fields.md](docs/json-and-fields.md).

- Harbor Street bakery walkthrough
  (`examples/sales-rollup/`): read `sales.xlsx`, compute `$line_total`,
  keep rows over 25, write SQLite and Arrow, and show the matching
  `gsheets write`. Copy-and-paste Command Prompt and Linux/macOS
  lines for ARROW, SQLITE, EXCEL, and GSHEETS live in
  [examples/README.md](examples/README.md). Harvested catalog:
  [docs/examples-reference.md](docs/examples-reference.md).

- The Additional stages section of [docs/STATUS.md](docs/STATUS.md)
  now points at [docs/json-and-fields.md](docs/json-and-fields.md)
  for field-path rules (`$qty`, `$a.b`, `$books.0.title`).

## [0.5.0] - 2026-12-03

- **PARQUET** reader and writer, behind the `parquet` cargo feature (on
  by default, and included in release archives and in pipe-gui). The
  reader is `parquet <path> [$column ...]`. It must be the first stage,
  and it opens the path itself: one file, or a folder of Spark-style
  part files (Hive partitions, skip `_SUCCESS` / `*.crc` / `_` / `.`
  names). Each row is one compact JSON object, so
  `$field` paths work in SPEC, PICK, SORT, LOOKUP, and the rest. An
  optional list of `$column` names selects columns; a selected column
  that is missing is null. Rows stream one batch at a time. A missing or
  unreadable file fails the same way a missing path fails `<`. The
  writer is `parquet write <path> [SNAPPY|ZSTD|GZIP|LZ4|UNCOMPRESSED]`.
  SNAPPY is the default. It must not be first, and it copies records
  through when its output is connected, like `>`. The schema is inferred
  from the first non-null value of each field; a field that stays null
  is optional UTF-8. Extra keys are ignored. Integer and float in one
  field become float before the first row group is written; integers in
  a float column are written as floats. After a flush, a float in an
  integer column fails and suggests writing the first values as
  decimals. Other type mismatches fail and name the field, the record,
  and the types. Official
  `parquet` crate 59.3.x (arrow feature, snappy/gzip/lz4/zstd; not 60.x).
  User page: [docs/json-and-fields.md](docs/json-and-fields.md).
- Records keep the JSON object they already parsed, so `$field` lookup
  in SPEC, PICK, SORT, LOOKUP, and the rest parses at most once. Stages
  that rewrite bytes start with no cache; pass-through keeps it. When
  TRACE is off, read and write no longer build preview strings. A
  500,000-row Parquet pipeline on Linux went from 2.18 s to 0.45 s
  (about 4.9×).

## [0.4.1] - 2026-12-01

This is a GUI-only usability follow-up. Command-line `pipe` is unchanged.

The GUI undoes and redoes graph edits. Adding a stage, splicing,
connecting, disconnecting, deleting, moving a box (one step per
finished drag), and Auto layout all go on the same list, capped at a
hundred steps. A new edit after undo clears redo. **Edit** sits next
to **View** with named **Undo** and **Redo** entries and the usual
shortcuts (Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z; ⌘ on macOS). Those keys
stay with Source and Properties while a text field is focused.
Typing in those fields joins the same list when you leave the field,
as one step, rather than a step per keystroke.

Connecting stages on the graph is easier: connection points paint a
larger handle, the nearest point lights up on hover, a press stays
large when you Fit, and you can release on a stage box as well as on
a point. A missed drop on empty canvas no longer disconnects.
The painted circles are a little smaller now (about 9 px idle, about
12 px when lit) so they sit more neatly on the boxes; press, snap,
and drop-on-box behavior are unchanged.

The mock HTTP server used in tests serves keep-alive retries on the
same socket and shuts the write half down cleanly. On Windows it
closes after one response so a 503 retry is not aborted.

## [0.4.0] - 2026-11-30

The GUI lists your own REXX and Python stages under **My REXX and
Python stages**. Panes can be resized, docked, floated, auto-hidden,
closed, and reopened, and the arrangement is remembered. A new `HTTP`
stage makes web requests from a pipeline. `UNTAG`, `HTMLDECODE`, and
`HTMLENCODE` strip markup and convert HTML character references.
`HTMLTABLE` turns an HTML table into records. The workspace Rust version
is 1.85. Reset layout applies on the next frame so the window stays
open. If the GUI hits an error after it has opened, it shows the
error once instead of restarting itself in a different graphics mode.

Added:

- **HTMLTABLE** stage. It reads HTML records and writes one record per
  table row. The default is the first table; a number selects the nth
  table, `CONTAINING` keeps tables whose caption or cell text holds a
  string, and `ALL` writes every selected table with an empty record
  between tables. Cells are separated by a tab (`SEPARATOR` xorc or
  `TAB`; `CSV` writes quoted comma-separated rows). Header rows stay
  unless `NOHEADER` is set. Tags come off, character references decode,
  a non-breaking space becomes a space, and cell blanks collapse.
  Footnote markers in `sup.reference` are dropped unless `REFERENCES`
  is set. A `colspan` or `rowspan` cell occupies its grid; extra
  columns and later rows in the span are empty. A nested table is a
  table of its own. User page: [docs/html-text.md](docs/html-text.md).
- **UNTAG**, **HTMLDECODE**, and **HTMLENCODE** stages. `UNTAG` removes
  HTML and XML tags from each record, drops comments and the content of
  `script` and `style` elements, and keeps tag state across records.
  `BLANK` writes a space for each tag. `HTMLDECODE` converts named HTML5
  character references, decimal `&#160;`, and hex `&#xA0;` to characters;
  unknown or malformed references stay as they are. `&nbsp;` becomes a
  non-breaking space; `BLANK` writes a space instead. `HTMLENCODE` writes
  `&`, `<`, `>`, quotes, and apostrophes as `&amp;`, `&lt;`, `&gt;`,
  `&quot;`, and `&apos;`. User page:
  [docs/html-text.md](docs/html-text.md).
- **HTTP** stage, behind the `http` cargo feature (on by default, and
  included in release archives and in pipe-gui). As the first stage it
  makes one request to the url. Later in a pipeline it makes one request
  per input record. `{$field}` in the url is replaced by that field,
  URL-encoded. Primary output gets OK replies (2xx plus `OK` codes).
  Secondary output gets one JSON record per failure; when it is not
  connected, the first failure fails the stage. Secrets come from
  `HEADER key ENV variable` and `BEARER ENV variable`. `DELETE` needs
  the `WRITE` keyword. Shared client, worker, and secrets live in the
  `pipe-net` crate (ureq 3, rustls with ring, operating-system trust
  store). User page: [docs/outside-world.md](docs/outside-world.md).
  Design: [docs/design/outside-world-stages.md](docs/design/outside-world-stages.md).
- Wikipedia population example: `HTTP GET … LINES` fetches the
  states-by-population table. `HTMLTABLE` turns the first table into
  rows, and the rest of the pipe prints the ten largest states, the
  states that lost people, or all fifty as CSV.
  [examples/wikipedia-population/](examples/wikipedia-population/README.md).
- Workspace `rust-version` is 1.85 (ureq 3 needs it).
  `rust-toolchain.toml` stays on plain `stable`.
- **My REXX and Python stages** in the Palette lists `.rexx`, `.rex`,
  and `.py` files from a scripts folder (default `%USERPROFILE%/pipes`
  on Windows, `~/pipes` on macOS and Linux). **Change folder**
  remembers the path in `gui.json`. `--scripts-folder` sets it for this
  session. Drop a row onto the graph and Source gets a path relative to
  the working directory. **My pipes** stays empty.
- Flexible panes in the GUI: Source, Palette, the graph, Properties,
  Records, and Console and messages can be resized, re-docked, grouped
  in tabs, floated, auto-hidden to an edge strip, and closed. The graph
  cannot be closed. **View** reopens a closed pane. **Reset layout**
  restores the default arrangement (Source, Palette, the graph, and
  Properties across the top, Records and Console below). The dock tree,
  sizes, and pin state are stored in `gui.json`. A corrupt or old
  layout uses the default. The title row and the Marks legend stay
  fixed. How `pipe` parses and runs is unchanged.

Fixed:

- **Reset layout**, reopen, and pin or unpin apply at the start of the
  next frame so the accessibility tree stays valid. On Windows this
  stopped a panic in AccessKit when choosing **View → Reset layout**.
- If the GUI hits an error after it has opened, it shows the error
  once instead of restarting itself in a different graphics mode.

## [0.3.4] - 2026-11-25

With Show records set to On the graph, the records popup sizes to its
tables. It stays on the graph canvas when that canvas is wide enough,
and otherwise keeps a readable width over the neighbouring pane so
status lines are not clipped. It always stays inside the window.

Changed:

- Clicking a stage with **Show records** set to **On the graph** opens a
  records popup that starts compact and grows with the tables. When the
  graph canvas is wide enough, the popup stays on the canvas. When the
  canvas is narrower than about 260 pixels, the popup keeps that floor
  width (or the tables’ natural width if smaller), wraps status lines,
  and may cover Palette or Properties. It stays inside the window and
  sits on the side with more room. Overflow in the grids still scrolls
  inside the popup. The popup no longer uses a large first-frame size
  that spilled over Properties and Console.

## [0.3.3] - 2026-11-25

Copy as Mermaid copies the pipe currently shown in the GUI onto the
clipboard as a fenced Mermaid flowchart. The command is on the title
row and on the canvas context menu. Horizontal layout is left to
right; Vertical is top to bottom.

Added:

- **Copy as Mermaid** on the title row and on the canvas context menu.
  The clipboard text is a fenced Mermaid flowchart of the shown pipe,
  including connections and secondary streams. Horizontal layout emits
  left-to-right (`flowchart LR`); Vertical emits top-to-bottom
  (`flowchart TD`). Console confirms the copy. Command-line `pipe` is
  unchanged.

## [0.3.2] - 2026-11-19

The mouse wheel follows the pane under the pointer. Connection lines
take a short right-angle route and stay out of stage boxes. Palette
groups start collapsed. A Source error sits under the editor. Console
can be cleared. Layout, Show records, and the last Open folder are
remembered in `gui.json`. After Run, Console talks about the pipeline,
not a “spec”.

Changed:

- After Run, Console says *Run started. Any files the pipeline writes
  are written now.* It no longer says “spec” for the pipeline (that
  word is the SPEC stage).
- Layout (Horizontal or Vertical), **Show records**, and the last
  folder a `.pipe` was opened or saved are stored in a small JSON file
  in the per-user config directory and applied at the next launch. A
  missing or corrupt file uses the defaults. Open and Save as start in
  that folder. How the pipe runs is unchanged.
- Right-click **Console and messages** and choose **Clear**, or press
  **Clear** in that pane’s header, to empty the log and CONSOLE output
  shown there. A run in progress still writes new lines. Source and
  how the pipe runs are unchanged.
- A parse or operand error in Source still squiggles the bad span.
  The message is a wrapping line under the editor, and a hover on the
  squiggle. It is not painted over the source text.
- Right-angle connections prefer a short L or a gutter between rows
  instead of looping around a block of stages. A connection whose dest
  sits below the writer goes through the gap between the boxes; it does
  not run through a stage or wrap to the far side of a port.
- When several long connections run side by side, each one has its own
  offset track a full grid cell apart, with a margin under the stage
  row, and a clean bend. They no longer share one horizontal bar.
- Auto layout still uses one row (or column) per pipeline. A secondary
  pipeline sits under (horizontal) or beside (vertical) the writing
  stage’s output, so the feed drops straight down (or across) and does
  not run backward or leave with a stub jog. Positions still stay for
  the session; Auto layout on Open or on the button.
- Wheel, Shift+wheel, Ctrl+wheel zoom, two-finger pan, and pinch act on
  whichever pane is under the pointer. Leaving the graph and coming back
  no longer requires a click on empty canvas. Clicking a stage is not
  required either. Source, Palette, Properties, and Records keep the
  same pointer-based scroll as before.
- Palette groups start collapsed (headings only). Expand or collapse
  stays for this session.

## [0.3.1] - 2026-11-14

On the graph, the mouse wheel scrolls instead of zooming. Stage boxes
are more compact. Connection lines are thinner; a selected or
highlighted connection still stands out. A long Source pane scrolls.

Changed:

- Plain wheel scrolls the graph vertically. Shift+wheel scrolls
  horizontally. Ctrl+wheel (⌘+wheel on macOS) zooms on the pointer.
  A touchpad two-finger scroll pans; pinch zooms. **Zoom −** / **Zoom +**
  are unchanged.
- Stage boxes use less padding and a shorter default size. Auto layout
  gaps shrink to match. Names stay readable, and a secondary stream
  still takes its own row or column.
- Connection lines are about half as thick. Selected, hovered, and
  splice-target connections stay thicker.
- Source, Palette, Properties, and Records scroll with the wheel and
  show a bar when the content is taller than the pane. Selecting a
  stage keeps that text in view in Source. Wrapping follows the pane
  width if you resize it.

## [0.3.0] - 2026-11-12

The GUI **Palette** lists catalog stages in six groups. Drag a stage
onto a blank canvas to start a pipe, near a connection point to wire
it (the point lights up), or onto a connection to splice it in.
Drag from one connection point to another to wire a secondary stream;
Source writes the labels and `(ENDCHAR ?)` as you go. Dropping,
splicing, wiring, or deleting re-runs Auto layout on the pipe so boxes
do not overlap, primary connections do not loop backward, and a
secondary stream takes its own row or column. **Layout: Horizontal /
Vertical** (next to Right-angle edges) chooses the direction for this
session; Horizontal is the default. Vertical flows the primary stream
top to bottom with connection points on the top and bottom of each
box; secondary streams sit in their own column. Stages with more than
one stream spread their connection points; stream words sit on the
connection, not twice. Boxes stay wide enough for the stage name.
Delete a stage (Delete key or the graph menu) and, when it had one
input and one output, those ends join. Disconnect a connection from
its menu or by dragging a wired point onto empty canvas. Edits stop a
run. Positions stay for the session; Auto layout on Open or on the
button. Connection-point words in Properties stay display-only. This
does not change how a pipe runs.

This **changes how a pipe runs**. A stage that looks up a `$field`
(LOOKUP, SORT, COLLATE, SPEC, and the other `$field` stages) still
treats a missing field as empty, so pipes that already succeed keep
succeeding. It now **warns** once, naming the stage, its position, the
field, and the fields the record does have:

`LOOKUP (stage 3): field $owner_i not found in input record; it has owner_id, name, ...`

That is a **warning, not an error**. Missing fields have always been
empty. Optional-key pipes and empty-key matches currently finish.
Making them fail would break those pipes. A typo such as `$owner_i`
for `$owner_id` still matches on the empty key at LOOKUP and fails
later; the warning points at LOOKUP so you do not have to guess.
JSON GET still errors when the field is missing. A non-object record
is still an error on the stages that already failed that way.

In the GUI the stage box is marked, the same message appears in
Records and Console, and Source and the Properties operands line
squiggle the `$field` once records have flowed
(`no field owner_i in the input; did you mean owner_id?`).

`tuck.py` and `pack.py` errors name both records and the keys they
actually have.

## [0.2.4] - 2026-11-11

On the graph no longer repeats grids in Records. Grid frames grow with
their columns and can be resized.

Changed:

- When **Show records** is **On the graph**, the Records pane is a
  short hint instead of duplicating the hover-card grids. Switch back
  to **In Records pane** and the grids for the selected stage or
  connection come back immediately.
- Each record grid grows as you widen its columns, including nested
  grids, in the Records pane and on the hover card. Drag the grid's
  right or bottom edge to resize the frame. When the grid is wider
  than the Records pane or the hover card, that pane or card scrolls.

## [0.2.3] - 2026-11-11

Record grids let you drag a column header border to widen or narrow.

Added:

- Drag the right border of a column header to change that column's
  width, in every record grid: the Records pane (**→ Received**,
  **Sent →**, **↓ Discarded**) and the hover-card grids in **On the
  graph**. A resize cursor appears on the border. Columns have a short
  minimum width. Long cells still ellipsize; the full value is on
  hover. Double-click the border to fit the column to its contents.
  Widths stay as you Step or Run, and are remembered per stage or
  connection.

## [0.2.2] - 2026-11-11

**Show records** on the Run row: hover peek by default, or record grids
on the graph. The choice is remembered.

Added:

- **Show records** on the Run row chooses where grids appear. **In
  Records pane** (default) keeps the short hover peek from 0.2.1;
  clicking a stage or connection still fills the Records pane.
  **On the graph** restores the full hover card with record grids, and
  the card stays open when the pointer moves onto it so you can scroll
  or select. The choice is remembered between sessions and is not
  reset by **Run again**, **Step again**, or **Restart**.

Fixed:

- Release helpers find a draft GitHub Release by listing releases and
  matching `tag_name`, including drafts whose URL is `untagged-*`. The
  Publish draft job can then run `gh release edit --draft=false --latest`.
  A `release: published` packaging run skips the rebuild when the sixteen
  files are already on that Release.

## [0.2.1] - 2026-11-10

GUI polish: truncated stage names, Records order, site icon, finish and
restart, and a short hover peek. Merging a release-intent pull request
now uploads all sixteen files in the same run.

Added:

- The `pipe-gui` window uses the Portable Pipelines site logo (the same
  mark as https://portable-pipelines.github.io). Windows embeds that
  icon in `pipe-gui.exe`.

Changed:

- Hover on a stage or connection is a short peek: name, full clause,
  status word, and in/out counts in plain words (`Read 5, wrote 5`).
  Record grids live only in the Records pane. Click a stage or
  connection to select it and see its records there. The peek says
  `Click to see records below.`

Fixed:

- Stage boxes show a "…" when the argument text does not fit. File
  stages (`<`, `>`, `>>`) keep the end of the path visible. Hover a box
  for the full clause.
- The Records pane for a selected stage shows Received first, then Sent.
  A waiting or status line stays with the section it describes.
- Stepping a multi-stream FANOUT pipeline to the last record finishes
  the session (return code, closed output files) instead of leaving
  every stage marked done while status stays Paused.
- After Finished or Stop, **Step again** / **Run again** / **Restart**
  start a new session from the top. Source and layout stay; marks,
  counts, and Records reset. The console says `Started again.` Step
  during a live Run pauses at the next record.
- The reusable `release.yml` packaging-mode job follows `workflow_call`
  inputs (`caller: intent`, tag, upload) when GitHub reports the parent
  event name `push` inside a called workflow.

## [0.2.0] - 2026-11-09

A native desktop GUI (`pipe --gui`), `json objects`, Cedar
Cove marina examples, public `docs/` in the release archives, and
chat-driven release automation.

Added:

- Native GUI. `pipe --gui` opens a sibling `pipe-gui` window (native
  Rust `egui`). **Run** and **Step** start a real session. The graph
  shows in/out counts, waiting/idle/done marks, orthogonal connections
  in the column gutter, and a spreadsheet-style records grid (hover
  popup and Records pane). Quit and the window close box abort the
  session. GUI-owned helper children set Windows `CREATE_NO_WINDOW` so
  they skip a cmd flash. The Windows zip and Unix tarballs ship
  `pipe-gui` next to `pipe`, so `pipe --gui` works from the download.
  User guide (tutorial, walkthroughs, reference, glossary, FAQ):
  [docs/gui.md](docs/gui.md).
- The GUI renderer is wgpu first (Direct3D 12, Vulkan, Metal, or GL) and
  falls back to OpenGL via glow if wgpu cannot start.
  `--renderer auto|wgpu|glow` and `PIPE_GUI_RENDERER` override the choice.
  Forced backends do not fall back. A failed launch prints a
  plain-language cause. This is so a Windows laptop that has no local
  OpenGL 2.0 (but works over Remote Desktop) can still open the window.
- Cedar Cove marina examples: four CSV tables to nested JSON documents
  and back (`examples/marina/`). LOOKUP, COLLATE, `json split`/`json
  collect`, and small Python `tuck.py` / `pack.py` stages. See
  [examples/marina/README.md](examples/marina/README.md).
- Chat-driven release automation. After an explicit go, merging a
  dedicated release-intent pull request is what publishes. Merging
  ordinary work, including the automation setup itself, does not. See
  [docs/releasing.md](docs/releasing.md).
- Release zip and tarball packages include the public `docs/` folder
  next to `examples/`, so a binary download includes the same docs as
  the git tree. Local IBM PDFs under `docs/reference/` stay out. The
  Windows packager fails the zip if any `__pycache__` directory or
  `*.pyc` file is still in the staged tree (including `-ZipOnly`).
- `json objects` reads consecutive JSON objects and writes each complete
  object as one pipeline record as soon as it closes. The objects may be
  pretty-printed across records from `<`, adjacent in one record, or one
  object per line. Downstream `take 10` can stop without parsing the rest
  of the file. Only JSON objects are accepted; a top-level array still
  uses `json array`. MongoDB shell constructors such as `ObjectId(...)`
  are not converted. Example
  [examples/objects.json](examples/objects.json). A representative Python
  comparison (not John's `json_objects.py`) lives in
  [scripts/bench-json-objects/](scripts/bench-json-objects/).

## [0.1.6] - 2026-11-05

JSON and CSV stages, `$field` references in SPEC, PICK, SORT, LOCATE,
NLOCATE, CHANGE, COLLATE, and LOOKUP, host file stages FILEBACK,
FILERAND, FILEFAST, FILESLOW, and FILEUPDATE, CRC, INSTORE and
OUTSTORE, and a fix so a REXX stage that stops early severs unread
input. Each published archive is also uploaded under a stable name
with no version.

Added:

- JSON and CSV stages. A record may be one JSON object. `json add $total
  = expr`, `json set`, `json delete`, `json keep`, and `json get` edit
  or extract fields. `$qty`, `$a.b`, and `$books.0.title` (dot plus
  0-based integer; `$books[0].title` also works) are one more kind of
  input range in SPEC, PICK, SORT, LOCATE, NLOCATE, CHANGE, COLLATE,
  and LOOKUP. A
  numeric path segment is an array index on an array and an object key
  on an object. Negative indexes count from the end.
  `json split $books` writes one record per array element (`KEEP`
  copies parent fields). `json collect $books` joins object records
  into `{"books":[...]}`. `json array` expands a top-level JSON array
  (one line or pretty printed over many records) into object records;
  the whole document is held in memory. JSON ADD strings use `"text"`;
  after `+`, `/!/` is also a string (`/` after a value stays
  division). `csv` reads a header row and later rows as JSON objects
  (RFC 4180 quoting; numbers are detected unless you write `csv
  strings`). `csv write` writes JSON objects back to CSV. Design
  notes: [docs/design/json-rows.md](docs/design/json-rows.md).
  Examples: [examples/json_rows.txt](examples/json_rows.txt),
  [examples/orders.csv](examples/orders.csv),
  [examples/library.json](examples/library.json),
  [examples/catalog.json](examples/catalog.json),
  [examples/quoted.csv](examples/quoted.csv),
  [examples/contacts.csv](examples/contacts.csv),
  [examples/notes.txt](examples/notes.txt),
  [examples/scores.json](examples/scores.json),
  [examples/broken.json](examples/broken.json),
  [examples/guest.json](examples/guest.json),
  [examples/inbox.json](examples/inbox.json),
  [examples/aisles.json](examples/aisles.json),
  [examples/libs.jsonl](examples/libs.jsonl).
- User-facing reference for JSON rows and CSV:
  [docs/json-and-fields.md](docs/json-and-fields.md).
- FILEBACK (also DISKBACK) reads a host file last record first. It must be
  first. A missing file is an error, the same way `<` reports one.
- FILERAND (also DISKRAND) reads selected records or ranges from a host
  file (`n`, `n-m`, `n-*`, `*-m`, `*-*`, `n.count`, plus RECNO). BLOCKED
  is rejected. The file is indexed in memory.
- FILEFAST (also DISKFAST) is the same host-path stand-in as DISK.
- FILESLOW (also DISKSLOW) is FILEFAST with optional FROM recno.
- FILEUPDATE (also DISKUPDATE) replaces records whose numbers sit in
  columns 1-10 of each input record. A different-length replacement
  keeps later records.
- CRC writes a 16-bit CRC16I checksum of the concatenated input as two
  big-endian bytes (polynomial 0x8005, initial 0x8000). APPEND and a
  secondary output work as documented. This is a subset: the result has
  not been checked against IBM CRC16I.
- INSTORE holds records until end of file and writes one opaque token.
  OUTSTORE reads that token and writes the stored records (reversed
  after INSTORE REVERSE), then releases the buffer. They work across
  CALLPIPE in the same process. Example
  [examples/reverse_records.txt](examples/reverse_records.txt).
- Each published Release uploads every archive twice. The versioned
  name stays (`pipe-windows-x64-v0.1.6.zip`,
  `pipe-linux-x86_64-v0.1.6.tar.gz`, `pipe-macos-arm64-v0.1.6.tar.gz`,
  `pipe-macos-x86_64-v0.1.6.tar.gz`, each with a `.sha256` file). A
  second copy of the same bytes uses a stable name with no version:
  `pipe-windows-x64.zip`, `pipe-linux-x86_64.tar.gz`,
  `pipe-macos-arm64.tar.gz`, and `pipe-macos-x86_64.tar.gz`, each with
  its own `.sha256` file. The checksum names that file.
  `https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/`
  plus one of those stable names keeps working after later releases.

Fixed:

- JSON path resolution: `$aisles.0` and `$aisles[0]` select the object
  key `"0"` when that step is an object, and still index an array when
  that step is an array.
- After `csv strings`, `*` `/` `-` on a string are an error (`read
  without STRINGS, or use a number`). `+` still concatenates.
- PICK accepts `!=` (numeric not-equal) and `!==` (string not-equal),
  so you can write `pick $amount != /80/` without the `/=` / `/strings/`
  clash. SPEC expressions also accept `!=`.
- A PICK numeric operator (`!=`, `=`, `<`, `>`, `^=`, and the rest) on
  text now says which string operator to use (`!==`, `==`, `<<`, `>>`,
  `^==`, …) instead of `not a floating-point number`.
- GET and SPLIT missing-field messages echo the operand you wrote
  (`json get price` says `field price is missing`).
- A REXX stage that ends without reading the rest of its input now
  severs those connections. An upstream writer gets RC 12 and the
  pipeline finishes instead of stalling. ADDPIPE insert-between and the
  subset interpreter follow the same rule (issue #97).

## [0.1.5] - 2026-11-02

Live CALLPIPE from a Regina helper (including STEM and VAR), named
stream identifiers, a real ADDPIPE, and GitHub Actions CI on Linux,
macOS, and Windows.

Added:

- CALLPIPE issued from a Regina helper loans the stage's live streams
  in the parent (the same path as subset REXX and PIPCMD). An infinite
  producer plus downstream TAKE N stops early. SELECT, COMMIT, SEVER,
  ADDSTREAM, and STREAMSTATE go through the helper protocol, and I/O
  honours stream 1+. Example `examples/callpipe_stream.rexx` (PR #91).
- Reverse SHV (`0x1B` request, `0x85` reply) so STEM, VAR, VARSET,
  VARFETCH, REXXVARS, VARLOAD, and VARDROP in a parent-loaned CALLPIPE
  reach the helper's Regina pool, including while CALLPIPE, SELECT,
  COMMIT, or SEVER is in flight. Example `examples/callpipe_stem.rexx`
  (PR #93).
- Named stream identifiers. PRIMARY, SECONDARY, and TERTIARY are 0, 1,
  and 2. User names are case-insensitive and live on one stage. FANOUT
  and FANIN take identifier lists (`FANOUT LEFT RIGHT`). DEAL, GATHER,
  SELECT, ADDSTREAM, and STREAMNUM accept a name as well as a number.
  Design notes:
  [docs/design/named-stream-identifiers.md](docs/design/named-stream-identifiers.md)
  (PR #94).
- ADDPIPE is a real add to the running set. Nested stages join the
  caller's commit group and return at once (no wait, no restore).
  Input and output connectors insert the nested pipeline on the path
  so the caller keeps reading and writing. PIPCMD, subset REXX, and
  the Regina helper share that path (helper protocol `0x1C`).
  Connectors accept a caller stream name (`*.input.FOO:`). Example
  `examples/addpipe_demo.rexx` (PR #95).
- GitHub Actions CI (`.github/workflows/ci.yml`) runs the workspace
  test suite on `ubuntu-latest`, `macos-latest` (Apple silicon), and
  `windows-latest` for every pull request and every push to master.
  Linux and macOS require Regina and Python 3.10+. Windows uses the
  MSVC toolchain and the official Regina zip already used by the
  release job. The workflow does not sign binaries (PR #92).

Fixed:

- The dispatcher sleeps at most 1ms while only DELAY/BEAT waiters
  remain, then re-checks the nearest deadline. A full
  `thread::sleep(remaining)` on macOS can overshoot a 15ms wait by
  100ms, so BEAT missed 10ms intervals (PR #92).
- When one host sleep expires several DELAY/BEAT waiters, the
  dispatcher resumes the earliest deadline first (PR #92).
- Fixture specs that write `/tmp/...` are rewritten at run time to a
  harness temp directory, so harvested README lines stay `/tmp` and
  still run on Windows (PR #92).
- A CALLPIPE that names STEM or VAR no longer stays in the helper
  with buffered I/O. The TOLABEL leftover on that path is restored
  for the caller (PR #93).
- VARSET now shorts its input when the output severs, so a live
  CALLPIPE plus TAKE can stop an infinite producer the same way
  XLATE does (PR #93).

Limits that stay:

- `PIPE_REGINA_INPROC=1` still drains the whole stage, then runs, then
  flushes, including CALLPIPE and ADDPIPE.
- `SUSPEND` cannot yield the parent while Regina is in bytecode.
- Python stages stay single-stream and have no ADDPIPE.
- FANINANY has no identifier list.
- PRIMARY, SECONDARY, and TERTIARY cannot be renamed.
- A nested SELECT FOO does not see the caller's FOO. Names stay on the
  stage that defined them.

## [0.1.4] - 2026-11-01

A signed Windows `pipe.exe`, live Regina stages through a helper process,
and a one-line streaming CALLPIPE demo over host files.

Added:

- The Windows `pipe.exe` in the GitHub Release zip is Authenticode-signed
  by John Lynn via Microsoft Artifact Signing. A signed `pipe.exe` usually
  means fewer antivirus and Defender scan delays. The bundled `regina.dll`
  is third-party Regina and is not signed. Windows SmartScreen or Defender
  may still do a one-time cloud check the first time you run the program.
  The release workflow signs after the MSVC build and before the zip, using
  GitHub OIDC (no stored secrets). `workflow_dispatch` builds and signs
  without publishing a GitHub Release. Pull requests skip signing and stay
  a packaging dry run (PR #89).
- Real-Regina `.rexx` stages run in a helper process (the same `pipe`
  binary relaunched with a hidden flag). READTO, PEEKTO, OUTPUT, and
  SHORT go live through the dispatcher, so an infinite producer plus
  downstream TAKE N completes, and two Regina stages can sit in one
  pipeline. Framing is shared with Python stages; every I/O message
  carries a stream number (only stream 0 works today). CALLPIPE issued
  from the helper still buffers remaining input. `PIPE_REGINA_INPROC=1`
  keeps the old in-process drain path. Design notes:
  [docs/design/regina-out-of-process.md](docs/design/regina-out-of-process.md)
  (PR #88).
- Example, generator, and tests for streaming CALLPIPE over a set of host
  files. The headline is one `pipe` line: SPEC builds `callpipe < path |
  xlate | *:` from a path list and PIPCMD runs it (streams on every host,
  including a Windows zip with bundled Regina). A REXX stage is also
  here. Demos cover many small files, a few large files (watch RSS), and
  `take 10` stopping early (PR #87).
- XLATE and SPEC short their input when a downstream TAKE (or other
  SHORT) closes the output, so a nested `< file | xlate | *:` CALLPIPE
  and a SPEC-to-PIPCMD path list can finish instead of stalling
  (PR #87).
- A Regina stage that has already buffered its output stops flushing
  when the downstream stream is severed, instead of failing the
  pipeline with "stream severed". That is the in-process drain path
  (`PIPE_REGINA_INPROC=1`). The helper maps a severed write to OUTPUT
  RC 12 and does not fail the pipeline (PR #87).

Fixed:

- Windows GNU and MSVC compile of the Regina helper: `CreateFileW` needs
  the `Win32_Security` feature (its signature uses `SECURITY_ATTRIBUTES`),
  and `GENERIC_READ` is imported from `Win32::Foundation` in windows-sys
  0.59 (PR #88).

Limits that stay:

- CALLPIPE issued from a Regina helper still buffers remaining input.
- Only stream 0 is live on the Regina helper path.
- ADDPIPE is still a CALLPIPE alias, not a true add to the running set.
- Named stream identifiers for FANOUT, FANIN, DEAL, GATHER, SELECT, and
  ADDSTREAM are still planned.
- The bundled `regina.dll` in the Windows zip is third-party and unsigned.
  Windows SmartScreen or Defender may still do a one-time cloud check
  the first time you run `pipe.exe`.

## [0.1.3] - 2026-10-29

Streaming CALLPIPE for live callers, nine portable host stages, a
Regina drain fix so TAKE and DROP LAST work with REXX, and a
GitHub-built Windows zip with checksums and a build attestation.

Added:

- Nine portable host stages: VARDROP, DATECONVERT, GETFILES, GREG2SEC,
  SEC2GREG, STACK, SUBCOM, SYSVAR, and TIMESTAMP. 120 of the 254
  built-in programs in the Author's Edition catalog run today. The
  public picture is [docs/STATUS.md](docs/STATUS.md) (PR #83).
- VARDROP drops REXX variables (and stems ending in `.`) through
  CALLPIPE when Regina is loaded (PR #83).
- DATECONVERT converts the first word of each record between ISO,
  YMD/ORDERED, DMY/EUROPEAN, MDY/USA, JULIAN, and GREG. This is not
  an invented DATE stage (PR #83).
- GETFILES reads host files named on the input. A missing file is an
  error, or the path goes to the secondary output when that stream is
  connected (PR #83).
- GREG2SEC and SEC2GREG convert between `yyyymmddhhmmss` (and a few
  separated UTC forms) and whole seconds since 1970-01-01 00:00:00 UTC
  (PR #83).
- TIMESTAMP prefixes each record with a UTC `YYYY-MM-DD HH:MM:SS` stamp
  (PR #83).
- STACK is a process-wide FIFO or LIFO deque. SUBCOM COMMAND (and
  CMD/SYSTEM/SH/SHELL) runs the host shell. SYSVAR writes host
  environment values and a few computed names (OS, ARCH, PID, and
  friends) (PR #83).
- Streaming CALLPIPE for live callers. Nested stages join the parent
  dispatcher and borrow the caller's streams, so records move one at a
  time and memory stays bounded. `*:`, `*.input:`, `*.output:`,
  `*.input.n:`, `*.output.n:`, and PRIMARY / SECONDARY / TERTIARY
  connectors are honoured. TOLABEL, WHILELABEL, STRTOLABEL, and
  STRWHILELABEL leave their matching record for a live CALLPIPE caller
  to read again. PREFACE and APPEND use the same loan path (PR #82).
- The GitHub Release workflow now builds the Windows zip on a
  GitHub-hosted Windows runner with the MSVC toolchain, writes a
  `.sha256` checksum, attaches both to the release, and records a
  GitHub artifact attestation. Unix tarballs get the same attestation.
  `scripts/package-windows.ps1` still defaults to GNU for local use
  without Visual Studio; pass `-Target msvc` to match the release zip
  (PR #84).

Fixed:

- COMMAND and SUBCOM on Windows pass the command text to `cmd /C` with
  `raw_arg`, so a command that contains spaces is not wrapped as one
  extra quoted argv token. Nested quotes (PowerShell `-File`, `type`
  with a quoted path) then reach cmd the way a user would type them.
  Unix still uses `sh -c` (PR #83).
- The SUBCOM echo example is `literal echo hello|` with no space before
  `|`. A space there is a trailing blank in LITERAL, and Windows `ECHO`
  prints that blank (`hello `). Unix `echo` drops it, so the old line
  only looked portable (PR #83).
- On Windows, `tests::old_python_via_pipe_python_env` writes a `.cmd`
  stub that prints `3.9.18` instead of a `#!/bin/sh` script, which
  Windows cannot execute (os error 193). `query_python_version`
  accepts that stub (PR #83).
- A REXX stage running under Regina now treats an upstream SHORT (TAKE
  after its count, DROP LAST, and other stages that sever the output) as
  end of file. Previously the stage failed with RC 8 "stream severed"
  before the first READTO. The subset interpreter, Python stages,
  PIPCMD, and BUFFER/SORT already kept the records they had read
  (PR #81).

Limits that stay:

- DATECONVERT, GREG2SEC, SEC2GREG, and TIMESTAMP use UTC civil time.
  STACK is in-process, not the CMS console stack. SUBCOM does not
  implement CMS or TSO environments. SYSVAR does not implement CMS
  system variables.
- A Regina stage still drains its input, runs, then writes buffered
  output. Nested CALLPIPE from that host is not a live stream.
- ADDPIPE is still a CALLPIPE alias, not a true add to the running set.
- Named stream identifiers for FANOUT, FANIN, DEAL, GATHER, SELECT, and
  ADDSTREAM are still planned.
- The Windows `pipe.exe` in the GitHub Release zip is not
  Authenticode-signed yet.

## [0.1.2] - 2026-10-28

Old CMS script compatibility, the rest of the REXX pipeline commands
from Author's Edition Chapter 21, and tests that found two bugs.

Added:

- Labels may sit against the stage verb (`o:fanout`, `v:verify`,
  `short: locate 1`) and a label may stand alone as a stage (`| j: |`,
  `| i:|`, `? v: |`, `?short:`). Windows drives, URLs, and `x::y` stay
  one token (PR #77).
- DEBLOCK FIXED *n*, including a bare number (`deblock 2`) and bare
  DEBLOCK (FIXED 80). Input records are concatenated as a byte stream
  and then split every *n* characters; a leftover shorter group is
  written last (PR #77).
- SPEC field identifiers (`a:1`), IF/THEN/ELSE/ENDIF, SET (`:=` / `+=`),
  PRINT, PICTURE (a run of `9` digits), NOWRITE, counters `#0` to `#9`,
  and the operators `==`, `^=` / `/=` / `\=`, `//`, `+`, `-`, `*`, `/`
  (PR #77).
- ADDRESS PIPELINE commands that were missing: PEEKTO, ADDSTREAM,
  BEGOUTPUT, EOFREPORT, GETRANGE, ISSUEMSG, MAXSTREAM, MESSAGE,
  NOCOMMIT, RESOLVE, REXX (the command), SCANRANGE, SCANSTRING, SETRC,
  SEVER, STAGENUM, STREAMNUM, STREAMSTATE, and SUSPEND. Shared verbs
  (SEVER, RESOLVE, STAGENUM, STREAMNUM, STREAMSTATE, MAXSTREAM,
  SUSPEND, MESSAGE, and now ADDSTREAM, EOFREPORT, ISSUEMSG, SETRC, and
  REXX) use the same implementation as PIPCMD. REXX pipeline commands
  are now 22 complete and 4 limited (PR #78).
- PEEKTO looks at the next input record without consuming it. CALLPIPE
  `*:` then sees that unread record (PR #78).
- SELECT also accepts BOTH, a bare number, ANYINPUT, and the IBM
  abbreviations. COMMIT runs in the subset interpreter as well as
  Regina (PR #78).
- Example `examples/luhn.rexx`: an original Luhn mod-10 check that uses
  glued labels, DEBLOCK n, SPEC conditionals, and PEEKTO plus CALLPIPE
  `*:` (PRs #77 and #78).
- Dedicated tests per REXX pipeline command, plus matching depth for
  glued labels, DEBLOCK FIXED, SPEC conditionals, CMS not-equal rewrite,
  and the stall message. Named tests, Regina helpers, and `.pipefix`
  cases (PR #79).

Fixed:

- Subset `SETRC 7` then `EXIT 0` now keeps stage RC 7, matching the
  Regina runner (nonzero EXIT still wins) (PR #79).
- `SEVER OUTPUT` waits for an already written record to be consumed
  before severing, so that record is not dropped. IBM SHORT still
  drops the in-flight slot (PR #79).
- REXX stages rewrite CMS `/=` and `^=` to Regina `\=` outside quoted
  strings and `/* */` comments, so old CMS filters run unmodified
  (PR #77).
- A stalled pipeline now prints blocked stages in plain words and a
  short hint. The old debug dump is emitted only with `--trace`. Return
  code 8 is unchanged (PR #77).
- The Windows zip from `scripts/package-windows.ps1` drops `__pycache__`
  and `*.pyc`. The Unix release tarball already did (PR #77).

Limits that stay:

- CALLPIPE and ADDPIPE are still buffered (not streaming). After
  PEEKTO, `*:` feeds every remaining unread record in one nested run,
  so a Luhn check of several cards in one stream would still need one
  LITERAL injection per card until streaming CALLPIPE exists.
- BEGOUTPUT redirects SAY only in the subset interpreter. Regina SAY
  still goes to the terminal; use OUTPUT.
- NOCOMMIT is recorded but cannot undo the dispatcher auto-commit to
  level 0 before the stage body.
- ISSUEMSG has no IBM FPL message repository; it writes the number,
  optional component, and tokens as one pipeline message.
- SUSPEND is a no-op in the buffered Regina host (input was already
  drained).
- SPEC SELECT / ELSEIF / TODCLOCK, extra SPEC streams, full COBOL
  pictures, and named FANIN / FANOUT stream lists are still missing.

Not in this release: streaming CALLPIPE.

## [0.1.1] - 2026-10-27

REXX variable pool stages, so a REXX program running as a pipeline stage
can share variables with a nested pipeline through CALLPIPE.

Added:

- Six REXX variable pool stages: STEM, VAR, VARSET, VARFETCH, REXXVARS,
  and VARLOAD (PR #75). STEM and VAR act as a source when first in a
  pipeline and as a sink otherwise; VARSET and VARLOAD are filters;
  VARFETCH and REXXVARS must be first. They work in a REXX program
  running as a pipeline stage that uses CALLPIPE, and they need Regina.
  111 of the 254 built-in programs in the Author's Edition catalog run
  today. The public picture is [docs/STATUS.md](docs/STATUS.md).
- Examples `examples/photo_workflow.rexx` and `examples/varpool_demo.rexx`,
  and the design note [docs/design/rexx-variable-pool.md](docs/design/rexx-variable-pool.md).

Fixed:

- CALLPIPE from REXX now supports multi-stream pipelines with labels and
  `?`. It used to drop everything after the first `?`, so LOOKUP did not
  work from CALLPIPE.
- STEM as a sink no longer loses buffered records when its input stream
  is severed early (for example by LOOKUP).

Known limits: CALLPIPE is still buffered (not streaming). VARDROP is not
implemented yet.

## 0.1.0

First public release. A portable `pipe` command for Windows, macOS, and Linux,
measured against CMS/TSO Pipelines Author's Edition 1.1.11 (SL26-0018-05).

What ships:

- 105 of the 254 built-in programs in the Author's Edition catalog run today,
  including some with documented limits. The public picture is [docs/STATUS.md](docs/STATUS.md).
- 15 further portable host stages are planned. 133 programs that need CMS, z/VM,
  or other mainframe facilities are not planned.
- User-written REXX stages (Regina when installed, otherwise an embedded subset
  interpreter) and user-written Python 3.10+ stages.
- A Windows zip built on a maintainer laptop (`scripts/package-windows.ps1`).
- Linux x86_64 and macOS (arm64 and x86_64) tarballs from the GitHub Actions
  release workflow. Those tarballs do not bundle Regina or Python.
- Version option (`pipe --version`, `-v`, or `-V`) prints the version, e.g. `pipe 0.1.0`.
- New JUXTAPOSE example showing how to add the owning USER to each MDISK line. The pipeline uses STRFIND, SPEC, and JUXTAPOSE to pair USER lines with their following MDISK lines. See `examples/users.txt` and the guided tour scripts.

This release does not publish crates to crates.io. The workspace crates set
`publish = false` (the `pipe-cli` crate name is already taken there).

[0.7.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.3.4...v0.4.0
[0.3.4]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.2.4...v0.3.0
[0.2.4]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.6...v0.2.0
[0.1.6]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/portable-pipelines/portable-pipelines/compare/v0.1.0...v0.1.1
