# Portable Pipelines 0.6.0

This release adds ARROW, SQLITE, EXCEL, and GSHEETS readers and writers
so you can work with Arrow files, SQLite databases, Excel workbooks, and
Google spreadsheets the same way you already work with CSV and Parquet:
one JSON object per row, then `$field` in SPEC, PICK, SORT, and the
rest. A bakery walkthrough in `examples/sales-rollup/` reads an Excel
workbook, keeps the large lines, and writes SQLite and Arrow. `pipe
--version` prints `pipe 0.6.0`. The download is still `pipe` and
`pipe-gui`, plus examples, docs, and (on Windows) Regina.

## What this means for you

- `arrow` reads an Arrow IPC file or stream and writes one JSON object
  per row. It opens the path itself, so it must be the first stage.
  After that, the same `$field` paths you use after `csv` work here:
  `$customer`, `$amount`, `$region`, and `$qty`. From Command Prompt, in
  the folder that holds `pipe.exe`:

  ```text
  pipe "arrow examples\orders.arrow | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

  On Linux and macOS, from the unpacked folder, run the same pipeline
  with `./pipe` and single quotes around the specification so `$field`
  names reach `pipe` as those characters.

- An optional list of `$column` names keeps only those columns, in
  that order. A selected column that is not in the file is null.

  ```text
  pipe "arrow examples\orders.arrow $customer $qty | console"
  ```

  ```text
  {"customer":"Ann","qty":3}
  {"customer":"Ben","qty":1}
  {"customer":"Cam","qty":2}
  ```

- You can compute and filter those rows with the same stages you use
  on CSV. This command keeps the rows whose line total is greater than
  100:

  ```text
  pipe "arrow examples\orders.arrow | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
  ```

  ```text
  Ann spent 360
  Cam spent 400
  ```

- `arrow write` reads JSON object records and writes an Arrow IPC
  file. It must not be the first stage. When its primary output is
  connected, each record is copied through, the same way `>` copies
  through. Uncompressed IPC file format is the default. You can also
  ask for LZ4, ZSTD, or UNCOMPRESSED. Add `STREAM` to write the IPC
  stream format instead. The schema comes from the records as they
  arrive: each field’s type is the type of its first non-null value.
  Extra keys that were not in the first object are ignored. Integer and
  float in one field become float before the first batch is written.

  ```text
  pipe "< examples\orders.csv | csv | arrow write orders-out.arrow | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

- A folder of Arrow part files is read the same way a Spark Parquet
  folder is. Give `arrow` that folder and it reads every `*.arrow`,
  `*.feather`, and `*.ipc` file, recursively, in sorted path order, as
  one stream of records. It skips housekeeping (`_SUCCESS`, `*.crc`,
  and names that start with `_` or `.`). Hive-style folders such as
  `region=East` add `$region` to each record. Integers stay integers;
  other partition values stay strings. If the same column is in the
  file and in the folder name, the file’s value wins.

- `sqlite` reads a SQLite database file and writes one JSON object per
  row. It must be the first stage. The file is opened read-only: a
  missing path fails without creating an empty `.db` file, and a write
  statement in the reader cannot change the database. Give a bare table
  name to read every row. Give a delimited string to run SQL instead;
  any delimiter character works.

  ```text
  pipe "sqlite examples\orders.db orders | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

  ```text
  pipe "sqlite examples\orders.db #SELECT region, SUM(amount) AS total FROM orders GROUP BY region ORDER BY region# | console"
  ```

  ```text
  {"region":"East","total":320}
  {"region":"West","total":80}
  ```

- `sqlite write` reads JSON object records and writes them into a
  SQLite table. It must not be the first stage. When its primary output
  is connected, each record is copied through. The database file and
  the table are created when they do not exist. `APPEND` is the
  default. `REPLACE` drops and recreates the table first, so re-running
  the pipeline is repeatable. Schema comes from the first object’s
  keys. Extra keys are ignored. Integer and float in one field become
  REAL. Booleans become INTEGER 0 or 1. Nested arrays and objects
  become TEXT holding compact JSON. There is no separate SQLite
  install; `pipe` bundles it.

  ```text
  pipe "< examples\orders.csv | csv | sqlite write orders-out.db orders | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

- `excel` reads a workbook and writes one JSON object per row. It must
  be the first stage. It accepts `.xlsx`, `.xls`, `.xlsb`, and `.ods`.
  `SHEET` picks a worksheet by exact name, or a 1-based index when that
  token is not also a sheet name; the first sheet is the default.
  `RANGE` limits the cells. The first row of the sheet or range is the
  header unless `NOHEADERS`, which names columns `col1`, `col2`, and so
  on. Integers and finite floats stay JSON numbers. A whole float such
  as `120.0` becomes the integer `120`. Excel dates become
  `YYYY-MM-DD`. Empty cells become null. An Excel error cell such as
  `#DIV/0!` becomes that string.

  ```text
  pipe "excel examples\orders.xlsx | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

  ```text
  pipe "excel examples\orders.xlsx | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
  ```

  ```text
  Ann spent 360
  Cam spent 400
  ```

- `excel write` reads JSON object records and writes an `.xlsx`
  workbook. It must not be the first stage. When its primary output is
  connected, each record is copied through. `Sheet1` is the default
  sheet name. Column order is the order keys first appear. Nested
  objects and arrays become compact JSON strings. Missing keys and JSON
  null become blank cells. Zero input records still write a valid empty
  workbook.

  ```text
  pipe "< examples\orders.csv | csv | excel write orders-out.xlsx | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

- `gsheets` reads a Google spreadsheet and writes one JSON object per
  row. It must be the first stage. The first operand is a full
  spreadsheet URL or the bare spreadsheet ID. A sheet shared as Anyone
  with the link can view needs no token and no key file; that setting
  is in the ordinary Share menu. Header handling matches EXCEL. Replace
  `YOUR_SHEET_ID` with the ID from your spreadsheet URL:

  ```text
  pipe "gsheets YOUR_SHEET_ID | console"
  ```

  A private sheet, and every write, needs credentials. Use `TOKEN ENV`
  or `KEYFILE`. Do not put a token on the command line. If you omit
  both, the stage also looks at `GOOGLE_SHEETS_TOKEN` and
  `GOOGLE_APPLICATION_CREDENTIALS`. A service account JSON key is
  signed and exchanged for a bearer token. Share the spreadsheet with
  that service account’s email the same way you share with a person.
  Tokens and private keys never appear in errors.

- `gsheets write` reads JSON object records and writes them into a
  Google spreadsheet. It must not be the first stage. Credentials are
  required. When its primary output is connected, each record is copied
  through. `REPLACE` is the default: it clears the range, then writes a
  header row plus the data. `APPEND` adds rows; an empty range gets a
  header row first. Writes keep strings as strings, so they are not
  turned into formulas.

  ```text
  pipe "< examples\orders.csv | csv | gsheets write YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
  ```

- Harbor Street bakery is a self-contained walkthrough in
  `examples/sales-rollup/`. It reads `sales.xlsx`, computes
  `$line_total`, keeps the rows over 25, writes those rows to SQLite
  and Arrow, and shows the matching `gsheets write`. Create
  `examples\sales-rollup\out` before the write commands. From Command
  Prompt, in the folder that holds `pipe.exe`:

  ```text
  pipe "excel examples\sales-rollup\sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | spec $shop 1 / / next $pastry next / / next $line_total next | console"
  ```

  ```text
  Quay Side Almond croissant 60
  Quay Side Pecan bun 32
  Harbor Street Lemon tart 36
  Quay Side Rye loaf 28
  ```

  Copy-and-paste lines for a public Google Sheet read, and for
  authenticated `APPEND` / `REPLACE`, live in `examples/README.md`.

- The GUI lists ARROW, SQLITE, EXCEL, and GSHEETS under Device drivers,
  next to PARQUET and HTTP. Drop a reader at the start of a graph, or
  drop a writer after another stage and add `write` plus a path (or a
  spreadsheet URL or ID). Opening the graph does not call Google; Step
  and Run do.

JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets:
[docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/json-and-fields.md).

Harbor Street bakery walkthrough:
[examples/sales-rollup/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/examples/sales-rollup/README.md).

User guide (tutorial, walkthroughs, reference, glossary, FAQ):
[docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/gui.md).

## What's new

- The `ARROW` reader, `arrow <path> [$column ...]`, writes one JSON
  object per row so `$field` paths work in SPEC, PICK, SORT, LOOKUP,
  and the rest. It auto-detects an IPC file (`.arrow`, Feather v2
  `.feather`) or IPC stream (`.arrows`), or a folder of part files
  with Hive `col=value` partitions.
- The `ARROW` writer, `arrow write <path>` plus optional LZ4, ZSTD,
  UNCOMPRESSED, and STREAM. Uncompressed IPC file format is the
  default. It copies records through when its output is connected.
- The `SQLITE` reader, `sqlite <path> <table>` or `sqlite <path>
  /SELECT .../`. It opens the file read-only. A bare table name reads
  every row; a delimited string is SQL.
- The `SQLITE` writer, `sqlite write <path> <table>` plus optional
  APPEND or REPLACE. APPEND is the default. REPLACE drops and recreates
  the table. The database file and table are created when missing.
- The `EXCEL` reader, `excel <path>` plus optional SHEET, RANGE, and
  NOHEADERS. It reads `.xlsx`, `.xls`, `.xlsb`, and `.ods`.
- The `EXCEL` writer, `excel write <path>` plus optional SHEET. It
  writes `.xlsx`. Sheet1 is the default.
- The `GSHEETS` reader, `gsheets <url-or-id>` plus optional SHEET,
  RANGE, NOHEADERS, TOKEN ENV, and KEYFILE. A public sheet needs no
  credentials. Private reads need a token or a service-account key
  file.
- The `GSHEETS` writer, `gsheets write <url-or-id>` plus optional
  SHEET, RANGE, APPEND or REPLACE, TOKEN ENV, and KEYFILE. REPLACE is
  the default. Credentials are required. Tokens and private keys never
  appear in errors.
- Harbor Street bakery walkthrough in `examples/sales-rollup/`, plus
  copy-and-paste ARROW, SQLITE, EXCEL, and GSHEETS lines in
  `examples/README.md` and the harvested catalog in
  `docs/examples-reference.md`.
- The Additional stages section of `docs/STATUS.md` now points at
  `docs/json-and-fields.md` for field-path rules (`$qty`, `$a.b`,
  `$books.0.title`).

## Downloads

| File | Platform |
|---|---|
| [`pipe-windows-x64-v0.6.0.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.6.0/pipe-windows-x64-v0.6.0.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64-v0.6.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.6.0/pipe-linux-x86_64-v0.6.0.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64-v0.6.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.6.0/pipe-macos-arm64-v0.6.0.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64-v0.6.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.6.0/pipe-macos-x86_64-v0.6.0.tar.gz) | macOS on Intel (x86_64) |

The same bytes are also published without a version in the name:

| File | Platform |
|---|---|
| [`pipe-windows-x64.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-windows-x64.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-linux-x86_64.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-macos-arm64.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-macos-x86_64.tar.gz) | macOS on Intel (x86_64) |

Each archive has a matching `.sha256` file so you can check your download. The checksum names the file it belongs to. GitHub also records a build provenance attestation for each archive. The Linux and macOS tarballs do not include Regina or Python. Install those separately if you want them.

## Windows zip, checksums, and antivirus

The Windows `pipe.exe` and `pipe-gui.exe` in this zip are
Authenticode-signed by John Lynn via Microsoft Artifact Signing. A
signed program usually means fewer antivirus and Defender scan delays.
The bundled `regina.dll` is third-party Regina and is not signed.

Signing does not mean every warning is gone. Windows SmartScreen or
Defender may still do a one-time cloud check the first time you run
`pipe.exe` or `pipe-gui.exe`. Some antivirus products still treat a
new program they have not seen before as suspicious. That does not by
itself mean the file is harmful, and it does not by itself mean the
file is safe. We do not claim any scanner result.

You can check that the zip you downloaded is the one published with
this release:

1. From the GitHub Release page, download `pipe-windows-x64-v0.6.0.zip`
   and the matching `.zip.sha256` file. `pipe-windows-x64.zip` is the
   same zip under a stable name, with its own `.sha256` file.
2. In Command Prompt, in the folder that holds both files:

   ```text
   certutil -hashfile pipe-windows-x64-v0.6.0.zip SHA256
   type pipe-windows-x64-v0.6.0.zip.sha256
   ```

   The 64-character hex digest should match. Letter case does not
   matter. The same check works for `pipe-windows-x64.zip`.
3. If you use GitHub's CLI, you can also check the build provenance
   attestation for that zip:

   ```text
   gh attestation verify pipe-windows-x64-v0.6.0.zip --repo portable-pipelines/portable-pipelines
   ```

If a vendor still flags the file after the hash matches, please report
a false positive to that vendor and include the SHA-256. You are also
welcome to open a discussion or issue here so we know which product
complained. We cannot promise a particular scanner result.

## Known limits

- The window needs a working display. Renderer overrides are
  `--renderer auto|wgpu|glow` and `PIPE_GUI_RENDERER`.
- Copy and paste of stages is not in this release. Copy as Mermaid
  copies the diagram as text, not the stages themselves. Pipes that
  use pipe input or pipe output connectors (`*:`) are not rewritten
  from the graph yet. **My pipes** is an empty heading until later.
- `HTTP` and `GSHEETS` need a network. A live Wikipedia page can
  change, so the counts in the example output are a snapshot. A public
  Google Sheet needs Anyone with the link can view. A private sheet
  and every write need credentials.
- `parquet write`, `arrow write`, and `sqlite write` infer types from
  the first non-null value of each field. Extra keys after that first
  object are ignored. A type mismatch after a row group or batch is on
  disk fails the stage.
- `excel write` writes `.xlsx` only. It does not append to an existing
  workbook. The reader still opens `.xls`, `.xlsb`, and `.ods`.
- `sqlite` does not attach to a running database server. The reader
  opens a file read-only.

## Quick start

A small tip first: in `literal hello| console` there is no space before the `|`. Any space after the literal text becomes part of the record.

**Windows** (Command Prompt, from the unpacked folder)

```text
pipe.exe --version
pipe.exe --gui
pipe.exe --gui examples\marina\to-csv.pipe
pipe.exe --gui --scripts-folder "%USERPROFILE%\pipes"
```

**Linux and macOS** (use the file name for your platform)

```sh
tar -xzf pipe-linux-x86_64-v0.6.0.tar.gz
cd pipe-linux-x86_64
./pipe --version
./pipe --gui
./pipe --gui examples/marina/to-csv.pipe
./pipe --gui --scripts-folder "$HOME/pipes"
```

`pipe-linux-x86_64.tar.gz` unpacks into the same `pipe-linux-x86_64` folder. Each tarball unpacks into a folder named after the platform, such as `pipe-macos-arm64`.

**macOS note:** macOS may refuse to open `pipe` the first time because it was downloaded from the internet. If that happens, run this once from the unpacked folder: `xattr -r -d com.apple.quarantine .` (add `sudo` in front only if it reports a permissions error). Then `./pipe` runs normally.

To check which version you have, run `pipe --version` (`pipe.exe --version` on Windows). It prints `pipe 0.6.0`.

To run `pipe` from any directory, add its folder to your `PATH`.

## Requirements

- **Python stages** need Python 3.10 or later on the machine. `pipe` looks for `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`.
- **REXX stages** on Windows use the bundled Regina. On Linux and macOS, install Regina if you want `.rexx` stages to run through real Regina; otherwise they use the embedded subset interpreter.
- **The GUI** needs a working display. wgpu uses Direct3D 12 on Windows when it can. See [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/gui.md).
- **HTTP** and **GSHEETS** need a network. Secrets are read from environment variables (`HEADER key ENV variable`, `BEARER ENV variable`, `TOKEN ENV variable`) or from a `KEYFILE` path, not from literals in the specification.

## More

- Portable Pipelines GUI: [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/gui.md)
  (tutorial, walkthroughs, reference, glossary, FAQ)
- JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets: [docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/json-and-fields.md)
- Harbor Street bakery: [examples/sales-rollup/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/examples/sales-rollup/README.md)
- HTML tags, character references, and tables: [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/html-text.md)
- Talking to the outside world (`HTTP`): [docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/outside-world.md)
- Wikipedia population example: [examples/wikipedia-population/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/examples/wikipedia-population/README.md)
- What works today: [docs/STATUS.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/docs/STATUS.md)
- Changes: [CHANGELOG.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/CHANGELOG.md)
- Examples: [examples/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.6.0/examples/README.md)

Thank you for trying Portable Pipelines.
