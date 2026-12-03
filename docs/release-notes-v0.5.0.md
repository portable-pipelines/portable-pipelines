# Portable Pipelines 0.5.0

This release adds a PARQUET reader and writer so you can work with
Parquet files the same way you already work with CSV: one JSON object
per row, then `$field` in SPEC, PICK, SORT, and the rest. The reader
opens a file, or a Spark output folder with Hive `col=value`
partitions. The writer infers a schema from the objects that arrive.
Records also keep the JSON they already parsed, so later `$field`
stages do not parse again, and TRACE previews are skipped when TRACE
is off. A 500,000-row Parquet pipeline on Linux went from 2.18 seconds
to 0.45 seconds, about 4.9 times as fast. `pipe --version` prints
`pipe 0.5.0`. The download is still `pipe` and `pipe-gui`, plus
examples, docs, and (on Windows) Regina.

## What this means for you

- `parquet` reads a Parquet file and writes one JSON object per row.
  It opens the path itself, so it must be the first stage. After that,
  the same `$field` paths you use after `csv` work here: `$customer`,
  `$amount`, `$region`, and `$qty`. From Command Prompt, in the folder
  that holds `pipe.exe`:

  ```text
  pipe "parquet examples\orders.parquet | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

  On Linux and macOS, from the unpacked folder, run the same pipeline
  with `./pipe` and the same double-quoted line.

- An optional list of `$column` names keeps only those columns, in
  that order. A selected column that is not in the file is null.

  ```text
  pipe "parquet examples\orders.parquet $customer $qty | console"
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
  pipe "parquet examples\orders.parquet | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
  ```

  ```text
  Ann spent 360
  Cam spent 400
  ```

- Spark writes a folder of part files, not one file. Give `parquet`
  that folder and it reads every `*.parquet` part file, recursively, in
  sorted path order, as one stream of records. It skips Spark
  housekeeping (`_SUCCESS`, `*.crc`, and names that start with `_` or
  `.`). Hive-style folders such as `region=East` add `$region` to each
  record. Integers stay integers; other partition values stay strings.
  If the same column is in the file and in the folder name, the file’s
  value wins. A clone of the repository has a Spark 4.3.0 fixture built
  from `examples/orders.csv`:

  ```text
  pipe "parquet tests\fixtures\orders-spark $customer $region | sort | console"
  ```

  ```text
  {"customer":"Ann","region":"East"}
  {"customer":"Ben","region":"West"}
  {"customer":"Cam","region":"East"}
  ```

- `parquet write` reads JSON object records and writes a Parquet file.
  It must not be the first stage. When its primary output is connected,
  each record is copied through, the same way `>` copies through.
  SNAPPY is the default codec. You can also ask for ZSTD, GZIP, LZ4, or
  UNCOMPRESSED. The schema comes from the records as they arrive: each
  field’s type is the type of its first non-null value. Extra keys that
  were not in the first object are ignored. Integer and float in one
  field become float before the first row group is written.

  ```text
  pipe "< examples\orders.csv | csv | parquet write orders-out.parquet | console"
  ```

  ```text
  {"customer":"Ann","amount":120,"region":"East","qty":3}
  {"customer":"Ben","amount":80,"region":"West","qty":1}
  {"customer":"Cam","amount":200,"region":"East","qty":2}
  ```

- JSON, CSV, HTTP, and PARQUET keep the object they already built, so
  later `$field` stages parse at most once. When you are not using
  TRACE, `pipe` no longer builds those preview strings. That is the
  usual case, and it is part of why large JSON and Parquet pipelines
  are faster. A 500,000-row Parquet pipeline on Linux went from 2.18
  seconds to 0.45 seconds, about 4.9 times as fast.

- The GUI lists PARQUET under Device drivers. Drop it at the start of a
  graph to read a file or a folder, or after another stage and add
  `write` plus a path to write a file.

JSON rows, CSV, and Parquet:
[docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/json-and-fields.md).

User guide (tutorial, walkthroughs, reference, glossary, FAQ):
[docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/gui.md).

## What's new

- The `PARQUET` reader, `parquet <path> [$column ...]`, writes one
  JSON object per row so `$field` paths work in SPEC, PICK, SORT,
  LOOKUP, and the rest.
- The `PARQUET` writer, `parquet write <path>` plus optional SNAPPY,
  ZSTD, GZIP, LZ4, or UNCOMPRESSED. SNAPPY is the default. It copies
  records through when its output is connected.
- A Spark output folder is read directly: every `*.parquet` part file
  in sorted path order, Hive `col=value` folders become fields, and
  housekeeping files are skipped.
- Records keep parsed JSON, so `$field` stages do not re-parse, and
  TRACE previews are skipped when TRACE is off. A 500,000-row Parquet
  pipeline on Linux went from 2.18 seconds to 0.45 seconds, about 4.9
  times as fast.

## Downloads

| File | Platform |
|---|---|
| [`pipe-windows-x64-v0.5.0.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.5.0/pipe-windows-x64-v0.5.0.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64-v0.5.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.5.0/pipe-linux-x86_64-v0.5.0.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64-v0.5.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.5.0/pipe-macos-arm64-v0.5.0.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64-v0.5.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.5.0/pipe-macos-x86_64-v0.5.0.tar.gz) | macOS on Intel (x86_64) |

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

1. From the GitHub Release page, download `pipe-windows-x64-v0.5.0.zip`
   and the matching `.zip.sha256` file. `pipe-windows-x64.zip` is the
   same zip under a stable name, with its own `.sha256` file.
2. In Command Prompt, in the folder that holds both files:

   ```text
   certutil -hashfile pipe-windows-x64-v0.5.0.zip SHA256
   type pipe-windows-x64-v0.5.0.zip.sha256
   ```

   The 64-character hex digest should match. Letter case does not
   matter. The same check works for `pipe-windows-x64.zip`.
3. If you use GitHub's CLI, you can also check the build provenance
   attestation for that zip:

   ```text
   gh attestation verify pipe-windows-x64-v0.5.0.zip --repo portable-pipelines/portable-pipelines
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
- `HTTP` needs a network. A live Wikipedia page can change, so the
  counts in the example output are a snapshot.
- `parquet write` infers types from the first non-null value of each
  field. Extra keys after that first object are ignored. A type
  mismatch after a row group is on disk fails the stage.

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
tar -xzf pipe-linux-x86_64-v0.5.0.tar.gz
cd pipe-linux-x86_64
./pipe --version
./pipe --gui
./pipe --gui examples/marina/to-csv.pipe
./pipe --gui --scripts-folder "$HOME/pipes"
```

`pipe-linux-x86_64.tar.gz` unpacks into the same `pipe-linux-x86_64` folder. Each tarball unpacks into a folder named after the platform, such as `pipe-macos-arm64`.

**macOS note:** macOS may refuse to open `pipe` the first time because it was downloaded from the internet. If that happens, run this once from the unpacked folder: `xattr -r -d com.apple.quarantine .` (add `sudo` in front only if it reports a permissions error). Then `./pipe` runs normally.

To check which version you have, run `pipe --version` (`pipe.exe --version` on Windows). It prints `pipe 0.5.0`.

To run `pipe` from any directory, add its folder to your `PATH`.

## Requirements

- **Python stages** need Python 3.10 or later on the machine. `pipe` looks for `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`.
- **REXX stages** on Windows use the bundled Regina. On Linux and macOS, install Regina if you want `.rexx` stages to run through real Regina; otherwise they use the embedded subset interpreter.
- **The GUI** needs a working display. wgpu uses Direct3D 12 on Windows when it can. See [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/gui.md).
- **HTTP** needs a network. Secrets are read from environment variables (`HEADER key ENV variable`, `BEARER ENV variable`), not from literals in the specification.

## More

- Portable Pipelines GUI: [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/gui.md)
  (tutorial, walkthroughs, reference, glossary, FAQ)
- JSON rows, CSV, and Parquet: [docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/json-and-fields.md)
- HTML tags, character references, and tables: [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/html-text.md)
- Talking to the outside world (`HTTP`): [docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/outside-world.md)
- Wikipedia population example: [examples/wikipedia-population/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/examples/wikipedia-population/README.md)
- What works today: [docs/STATUS.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/docs/STATUS.md)
- Changes: [CHANGELOG.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/CHANGELOG.md)
- Examples: [examples/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.5.0/examples/README.md)

Thank you for trying Portable Pipelines.
