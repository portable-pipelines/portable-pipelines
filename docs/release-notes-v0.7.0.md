# Portable Pipelines 0.7.0

This release adds `LLM` so you can send a prompt to an OpenAI-compatible
language model from a pipeline, the same way `HTTP` fetches a URL: one
call as the first stage, or one call per input record. The providers
are OpenAI, Azure OpenAI, Ollama, and OpenRouter. It also stops
sending Google Sheets and HTTP credentials to a host taken from a URL
or a redirect, and updates a handful of lockfile crates for published
security issues. `pipe --version` prints `pipe 0.7.0`. The download is
still `pipe` and `pipe-gui`, plus examples, docs, and (on Windows)
Regina.

## What this means for you

- `llm` talks to a language model over the OpenAI-compatible chat
  completions API. Name a provider and a model with a colon, then a
  delimited prompt. OpenAI is `openai:<model>` and reads
  `OPENAI_API_KEY`. Azure OpenAI is `azure:<deployment>` and reads
  `AZURE_OPENAI_API_KEY` plus `AZURE_OPENAI_ENDPOINT` (the Azure
  OpenAI v1 API). Ollama is `ollama:<model>`, talks to
  `http://localhost:11434/v1` by default, and needs no key.
  OpenRouter is `openrouter:<model>`, talks to
  `https://openrouter.ai/api/v1`, and reads `OPENROUTER_API_KEY`. The
  split is on the first colon, so an Ollama tag such as
  `llama3.2:latest` stays part of the model name, and an OpenRouter
  id such as `anthropic/claude-sonnet-4` or
  `meta-llama/llama-3.3-70b-instruct:free` stays part of the model
  name too.

- As the first stage, `llm` makes one call and writes the reply as
  one record per line. With `json`, it asks the model for
  `{"records":[...]}` so OpenAI and Azure JSON mode (a top-level
  object) still yield one record per generated object. A bare array, a
  single object, or another wrapper whose only field is an array of
  objects are accepted too. The block below is a sample of the shape
  of the output; a live model writes its own customers. From Command
  Prompt, in the folder that holds `pipe.exe`:

  ```text
  pipe "llm ollama:llama3.2 /List five fictional customers with city and total/ json | console"
  ```

  ```text
  {"customer":"Ann Hale","city":"Boston","total":128.5}
  {"customer":"Ben Okada","city":"Denver","total":64}
  {"customer":"Cam Ruiz","city":"Austin","total":210}
  {"customer":"Drew Patel","city":"Seattle","total":95.25}
  {"customer":"Eve Nwosu","city":"Chicago","total":176}
  ```

  On Linux and macOS, from the unpacked folder, run the same pipeline
  with `./pipe` and single quotes around the specification.

- Later in a pipeline, `llm` makes one call per input record.
  `{$field}` and `{record}` fill the prompt, including nested paths
  such as `$address.city`. Any other `{` is copied as written, so a
  JSON example in the prompt stays as JSON. If the prompt has no
  placeholder, the input record is appended after a newline. The
  default is to write the reply in place of the input record.
  `into $field` keeps the original JSON object and adds the reply as
  that field. `json` asks for a JSON object and merges its fields into
  the input. `json` plus `into $field` stores the parsed JSON in that
  field, rather than merging. `into $field` as the first stage fails,
  because there is no input record to keep.

- `examples\reviews.csv` has the review text and a star rating. The
  pipeline reads those rows, asks Azure OpenAI for a short sentiment
  label, and keeps the original fields. `into $sentiment` adds the
  reply as a new field. The sentiments in that block are a sample of
  the shape of the output.

  ```text
  set AZURE_OPENAI_API_KEY=paste-the-key-here
  set AZURE_OPENAI_ENDPOINT=https://myres.openai.azure.com
  pipe "< examples\reviews.csv | csv | llm azure:my-deployment /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
  ```

  ```text
  {"review_text":"The marina office was helpful and the slip was clean","stars":5,"sentiment":"positive"}
  {"review_text":"The fuel dock ran out of diesel on Saturday","stars":2,"sentiment":"negative"}
  ```

  On Linux and macOS, from the unpacked folder, run the same pipeline
  with `./pipe` and single quotes around the specification so `$field`
  names reach `pipe` as those characters.

- The same reviews file works with OpenRouter. The id after
  `openrouter:` is passed through unchanged, including the slash. A
  variant tag after a second colon is kept as part of the model name
  too. The sentiments in that block are a sample of the shape of the
  output.

  ```text
  set OPENROUTER_API_KEY=paste-the-key-here
  pipe "< examples\reviews.csv | csv | llm openrouter:anthropic/claude-sonnet-4 /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
  ```

  ```text
  {"review_text":"The marina office was helpful and the slip was clean","stars":5,"sentiment":"positive"}
  {"review_text":"The fuel dock ran out of diesel on Saturday","stars":2,"sentiment":"negative"}
  ```

- `ENDPOINT url` points the request at another OpenAI-compatible root
  and does not send `OPENAI_API_KEY`, `AZURE_OPENAI_API_KEY`, or
  `OPENROUTER_API_KEY`. Those keys stay with that provider’s own host.
  If the other host needs a key, pass `KEY ENV` (or `TOKEN ENV`) with
  a variable that holds that host’s key. Do not point `ENDPOINT` at a
  local server and pass a production key. A literal key on the command
  line is rejected. Key values never appear in messages, the trace, or
  the GUI Records pane.

- The primary output gets successful replies. The secondary output
  gets one JSON record per failure, with `input`, `url`, `status`, and
  `error`. Request errors, refusals, content filtering, and invalid
  JSON when `json` was requested all go there. When the secondary
  output is not connected, the first failure fails the stage and names
  the stage position. `RETRY n` retries on connection errors, on 429,
  and on 5xx. `TIMEOUT seconds` is per request (the default is 60).
  `PARALLEL n` runs up to n calls at once and still writes replies in
  input order. `LIMIT n` caps the number of model calls in one run,
  including retries. The default is 1000. If another call would be
  needed after that, the stage writes the replies it already paid for,
  in input order, then fails rather than dropping those records. There
  is no cache in this version. `system` adds a standing system
  instruction.

- The GUI lists LLM under Device drivers, next to HTTP. It has one
  input and two outputs. Successful replies go to the primary output.
  Failures go to the secondary output when that connection is used.
  Drop it at the start of a graph to make one call, or after another
  stage to call once per record. Opening the graph does not call a
  model; Step and Run do. Stepping sends one request per step, and
  `PARALLEL` drops to 1 while stepping.

- Authenticated Google Sheets calls no longer send your token or
  service-account key to a host taken from the spreadsheet URL. Bearer
  tokens (`TOKEN ENV`, `GOOGLE_SHEETS_TOKEN`) and service-account JWTs
  go to `https://sheets.googleapis.com` and the key file’s
  `token_uri`, or to `PIPE_GSHEETS_API_BASE` when that variable is
  set. A spreadsheet URL is only used to pick the spreadsheet ID and
  an optional `gid`. Public unauthenticated CSV export is unchanged,
  including `PIPE_GSHEETS_EXPORT_BASE`. If you had been using a
  spreadsheet URL that named a non-Google host for a private read or
  a write, those credentials no longer go there. To talk to a
  different Sheets-compatible API host, set `PIPE_GSHEETS_API_BASE`.

- When `HTTP` or `LLM` follows a redirect, credential headers stay
  only when the next URL has the same origin. A redirect to another
  host, or from HTTPS to HTTP, drops `Authorization`, `Cookie`, Azure
  OpenAI’s `api-key`, and any other credential or environment-loaded
  header, so the secret stays with the host you named. Ordinary
  headers such as `Accept` still follow. Same-origin redirects still
  send those credential headers. If a server used to bounce you to a
  different host and still receive your token, that hop now arrives
  without it.

- A few lockfile crates were updated for published security issues
  and yanked versions (`serde_json`, `url`, `serde`, and the rest
  listed in the changelog). That does not change how you run `pipe`.
  Some remaining advisories stay because the patched libraries need a
  newer Rust or a breaking bump, and this workspace still builds on
  Rust 1.85.

Talking to the outside world (`HTTP` and `LLM`):
[docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/outside-world.md).

JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets:
[docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/json-and-fields.md).

User guide (tutorial, walkthroughs, reference, glossary, FAQ):
[docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/gui.md).

## What's new

- The `LLM` stage, `llm <provider>:<model> <delimited prompt>` plus
  optional JSON, INTO $field, SYSTEM, KEY ENV or TOKEN ENV, ENDPOINT,
  TIMEOUT, RETRY, PARALLEL, and LIMIT. Providers are `openai:<model>`,
  `azure:<deployment>`, `ollama:<model>`, and `openrouter:<model>`,
  split on the first colon so an Ollama tag or an OpenRouter id with
  slashes and extra colons stays on the model. All four use the
  OpenAI-compatible chat completions API.
- OpenRouter is `openrouter:<model>`. It talks to
  `https://openrouter.ai/api/v1` and reads `OPENROUTER_API_KEY`.
  Model IDs such as `anthropic/claude-sonnet-4` and
  `meta-llama/llama-3.3-70b-instruct:free` pass through unchanged.
- As the first stage it makes one call and writes one record per
  line. With `json` it asks for `{"records":[...]}` and writes one
  record per object. Later in a pipeline it makes one call per
  record. `{$field}` and `{record}` fill the prompt. Default
  middle-stage output replaces the record. `into $field` keeps the
  object and adds the reply. `json` merges object fields into the
  input.
- `ENDPOINT url` selects another OpenAI-compatible host and does not
  send `OPENAI_API_KEY`, `AZURE_OPENAI_API_KEY`, or
  `OPENROUTER_API_KEY`. Literal keys on the command line are
  rejected. Keys never appear in errors, traces, or GUI output.
- `LIMIT n` defaults to 1000 and counts retries. Paid-for replies
  are written in input order, then a further call fails rather than
  dropping those records. Failures go to the secondary output.
  Opening a graph does not call a model.
- `GSHEETS` no longer sends Google credentials to a non-Google host
  named in a spreadsheet URL. Credentials go to
  `https://sheets.googleapis.com` and the key file’s `token_uri`, or
  to `PIPE_GSHEETS_API_BASE` when that variable is set. Public
  unauthenticated CSV export is unchanged.
- The shared HTTP client no longer forwards credential headers when
  a redirect leaves the original origin, including an HTTPS-to-HTTP
  downgrade. Same-origin redirects still follow and still send those
  headers.
- Lockfile-only updates for published security issues and yanked
  crates: `serde_json` 1.0.157, `url` 2.5.9 with
  `form_urlencoded` 1.2.3, `serde` 1.0.230, `pin-project-lite`
  0.2.19, and `owned_ttf_parser` 0.25.3 with `ab_glyph` 0.2.33.

## Downloads

| File | Platform |
|---|---|
| [`pipe-windows-x64-v0.7.0.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.7.0/pipe-windows-x64-v0.7.0.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64-v0.7.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.7.0/pipe-linux-x86_64-v0.7.0.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64-v0.7.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.7.0/pipe-macos-arm64-v0.7.0.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64-v0.7.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.7.0/pipe-macos-x86_64-v0.7.0.tar.gz) | macOS on Intel (x86_64) |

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

1. From the GitHub Release page, download `pipe-windows-x64-v0.7.0.zip`
   and the matching `.zip.sha256` file. `pipe-windows-x64.zip` is the
   same zip under a stable name, with its own `.sha256` file.
2. In Command Prompt, in the folder that holds both files:

   ```text
   certutil -hashfile pipe-windows-x64-v0.7.0.zip SHA256
   type pipe-windows-x64-v0.7.0.zip.sha256
   ```

   The 64-character hex digest should match. Letter case does not
   matter. The same check works for `pipe-windows-x64.zip`.
3. If you use GitHub's CLI, you can also check the build provenance
   attestation for that zip:

   ```text
   gh attestation verify pipe-windows-x64-v0.7.0.zip --repo portable-pipelines/portable-pipelines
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
- `HTTP`, `LLM`, and `GSHEETS` need a network. A live Wikipedia page
  can change, so the counts in the example output are a snapshot. A
  live model writes its own text, so the sample replies in these notes
  are a snapshot of the shape. A public Google Sheet needs Anyone with
  the link can view. A private sheet and every write need credentials.
  `LLM` has no cache in this version. `LIMIT` defaults to 1000 and
  counts retries.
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
tar -xzf pipe-linux-x86_64-v0.7.0.tar.gz
cd pipe-linux-x86_64
./pipe --version
./pipe --gui
./pipe --gui examples/marina/to-csv.pipe
./pipe --gui --scripts-folder "$HOME/pipes"
```

`pipe-linux-x86_64.tar.gz` unpacks into the same `pipe-linux-x86_64` folder. Each tarball unpacks into a folder named after the platform, such as `pipe-macos-arm64`.

**macOS note:** macOS may refuse to open `pipe` the first time because it was downloaded from the internet. If that happens, run this once from the unpacked folder: `xattr -r -d com.apple.quarantine .` (add `sudo` in front only if it reports a permissions error). Then `./pipe` runs normally.

To check which version you have, run `pipe --version` (`pipe.exe --version` on Windows). It prints `pipe 0.7.0`.

To run `pipe` from any directory, add its folder to your `PATH`.

## Requirements

- **Python stages** are a program you write that reads records and writes records. You use one by naming the `.py` file in the pipeline. Python 3.10 or later needs to be on the machine. `pipe` looks for `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`.
- **REXX stages** are a program you write that reads records and writes records. You use one by naming the `.rexx` file in the pipeline. On Windows, Regina is bundled. On Linux and macOS, install Regina if you want `.rexx` stages to run through real Regina; otherwise they use the embedded subset interpreter.
- **The GUI** needs a working display. wgpu uses Direct3D 12 on Windows when it can. See [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/gui.md).
- **HTTP**, **LLM**, and **GSHEETS** need a network. Secrets are read from environment variables (`HEADER key ENV variable`, `BEARER ENV variable`, `TOKEN ENV variable`, `KEY ENV variable`) or from a `KEYFILE` path, not from literals in the specification.

## More

- Portable Pipelines GUI: [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/gui.md)
  (tutorial, walkthroughs, reference, glossary, FAQ)
- JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets: [docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/json-and-fields.md)
- Harbor Street bakery: [examples/sales-rollup/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/examples/sales-rollup/README.md)
- HTML tags, character references, and tables: [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/html-text.md)
- Talking to the outside world (`HTTP` and `LLM`): [docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/outside-world.md)
- Wikipedia population example: [examples/wikipedia-population/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/examples/wikipedia-population/README.md)
- What works today: [docs/STATUS.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/docs/STATUS.md)
- Changes: [CHANGELOG.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/CHANGELOG.md)
- Examples: [examples/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.7.0/examples/README.md)

Thank you for trying Portable Pipelines.
