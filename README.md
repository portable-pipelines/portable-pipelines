# Portable Pipelines

[![CI](https://github.com/portable-pipelines/portable-pipelines/actions/workflows/ci.yml/badge.svg)](https://github.com/portable-pipelines/portable-pipelines/actions/workflows/ci.yml)

Portable Pipelines is a portable implementation of IBM's **CMS Pipelines** (z/VM) for Windows, macOS, and Linux.

There was a particular pleasure in connecting simple stages into a pipeline. You named a few small programs, joined them with `|`, and records flowed from one to the next. Each stage only read records and wrote records; none of them called the next. John Hartmann created CMS Pipelines. In the VM community he was a legend, a truly great man, and a friend and mentor to many.

That way of working still holds on a PC. The same idea now reads a CSV of orders, an Excel workbook, or a prompt to a language model. You still plug stages together, and they still do not have to know about each other.

## Download

The command is `pipe`. These links always fetch the current release:

- [Windows x64](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-windows-x64.zip)
- [macOS on Apple silicon](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-macos-arm64.tar.gz)
- [macOS on Intel](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-macos-x86_64.tar.gz)
- [Linux x86_64](https://github.com/portable-pipelines/portable-pipelines/releases/latest/download/pipe-linux-x86_64.tar.gz)

The [website](https://portable-pipelines.github.io/) has the same files under [Install](https://portable-pipelines.github.io/#install), along with a longer tour. You can also open the [latest GitHub Release](https://github.com/portable-pipelines/portable-pipelines/releases/latest).

Unpack the archive and run the commands below from that folder. Each download includes `pipe`, the Portable Pipelines GUI, and the `examples` directory. If you are building from a clone, see [Build and run](#build-and-run).

## A first pipeline

This pipeline reads `examples/orders.csv`, which ships in the download and in this repository. The file has three customers, with a quantity and an amount on each row. The pipe keeps the customers who spent more than 100 and prints a short line for each.

On Windows, in Command Prompt:

```text
pipe "< examples\orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
```

On Linux and macOS:

```text
./pipe '< examples/orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
```

```text
Ann spent 360
Cam spent 400
```

A dollar sign followed by a field name, such as `$qty`, is the value of that field. On Linux and macOS the pipeline is in single quotes so those names reach `pipe` as written. To watch the same specification as a graph, run `pipe --gui` from the unpacked folder.

## Status

Of the IBM CMS Pipelines catalog, **128** built-in programs work in this port today, including some with documented limits. That is the IBM catalog count. Thirteen more stages, JSON, CSV, HTTP, UNTAG, HTMLDECODE, HTMLENCODE, HTMLTABLE, PARQUET, ARROW, SQLITE, EXCEL, GSHEETS, and LLM, sit beside that catalog. **137** programs that need CMS, z/VM, or other mainframe facilities are not planned. REXX pipeline commands (inside a REXX stage, counted separately) are **23** complete and **3** limited.

[What Portable Pipelines can do today](docs/STATUS.md) lists every stage you can run, what is still coming, and what this port will not implement.

## Requirements

- [Rust](https://rustup.rs/) 1.85+ (`rustup` installs `cargo` and `rustc`)
- On Windows without Visual Studio Build Tools, use the GNU host toolchain. The MSVC host needs `link.exe`. GitHub Release zips are built with MSVC (`x86_64-pc-windows-msvc`). The local packaging script still defaults to GNU so you can build a zip without Visual Studio. See [docs/packaging.md](docs/packaging.md).

```powershell
# Windows (PowerShell), if you do not have Visual Studio Build Tools:
rustup toolchain install stable-x86_64-pc-windows-gnu
# Optional: make GNU the default host so plain `cargo` uses it:
# rustup set default-host x86_64-pc-windows-gnu
```

## Build and run

```powershell
# Windows (PowerShell), from your clone
# Without Visual Studio, prefix cargo with the GNU toolchain:
#   cargo +stable-x86_64-pc-windows-gnu build --release
# Or set it once: rustup set default-host x86_64-pc-windows-gnu
cargo build --release
cargo run -p pipe-cli -- "literal hello| console"
.\target\release\pipe.exe "literal hello world| console"
.\target\release\pipe.exe "literal c|literal a|literal b | sort | console"
```

```bash
# Linux and macOS, from your clone
cargo build --release
cargo run -p pipe-cli -- "literal hello| console"
./target/release/pipe "literal hello world| console"
./target/release/pipe "literal c|literal a|literal b | sort | console"
```

The binary is named `pipe`. A space before `|` becomes part of the record (a trailing blank), so first-run examples write `literal hello| console` with no space before `|`.

A native GUI is a sibling program, `pipe-gui`, next to `pipe` in the GitHub Release. From the unpacked folder:

```text
pipe --gui
pipe --gui pipeline.txt
```

On Windows, from that folder: `pipe --gui`. `pipe --gui` looks for `pipe-gui` in the same folder as `pipe`; it does not search PATH. Press **Run** or **Step one record**. Tutorial, walkthroughs, reference, glossary, and FAQ: [docs/gui.md](docs/gui.md). Docs index: [docs/README.md](docs/README.md).

## Windows release zip

GitHub Actions builds the Windows zip on a GitHub-hosted Windows runner when a Release is published, including the chat-driven path that publishes after a reviewed release-intent pull request is merged. That zip is the MSVC `pipe.exe` and `pipe-gui.exe` (`x86_64-pc-windows-msvc`), plus examples, the public `docs` folder, the `pipelines` helper package, licenses, and Regina (`regina.dll`, `en.mtb`, `LICENSE-Regina.txt`) fetched from the official Regina 3.9.7 Windows x64 zip. A matching `.sha256` file is attached, and GitHub records a build provenance attestation. You do not need to build this zip on a laptop for a release. Maintainers: [docs/releasing.md](docs/releasing.md).

To pack a zip yourself from a clone, after `git pull`:

```powershell
powershell -File .\scripts\package-windows.ps1
```

That local default still uses the GNU host toolchain (`cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu -p pipe-cli -p pipe-gui`), so you do not need Visual Studio. The binaries are `target\x86_64-pc-windows-gnu\release\pipe.exe` and `pipe-gui.exe`. To match the GitHub Release zip (needs Visual Studio Build Tools):

```powershell
powershell -File .\scripts\package-windows.ps1 -Target msvc
```

The script copies `pipe.exe`, `pipe-gui.exe`, `examples\`, `docs\`, and the `pipelines\` helper package, copies `LICENSE-MIT` and `LICENSE-APACHE`, ships Regina when it can be found, copies MinGW runtime DLLs only if `pipe.exe` actually imports them, and writes `dist\pipe-windows-x64-<gitsha>.zip` plus `dist\pipe-windows-x64-<gitsha>.zip.sha256`. For a named archive, pass `-Version v0.1.6`. That also writes `dist\pipe-windows-x64.zip` and `dist\pipe-windows-x64.zip.sha256`, a second copy of the same zip under a name with no version. `dist\` is gitignored; do not commit third-party DLLs or the zip.

Overrides: `-NoBuild`, `-ExePath`, `-ReginaDir`, `-MingwBinDir`, `-OutDir`, `-NoRegina`, `-Version`, `-Target`. Auto-discovery matches `pipe-rexx` (env vars, PATH, common install dirs) and gcc/rustup for MinGW. CI uses `scripts/fetch-regina-windows.ps1` to download the official Regina zip; you can do that locally too.

Linux and macOS tarballs are built by the same GitHub Actions workflow. They do not include Regina or Python; install those with apt or brew. Details: [docs/packaging.md](docs/packaging.md).

## If your antivirus complains

Portable Pipelines is a new project. The Windows `pipe.exe` and `pipe-gui.exe` in the GitHub Release zip are Authenticode-signed by John Lynn via Microsoft Artifact Signing. A signed `pipe.exe` usually means fewer antivirus and Defender scan delays. The bundled `regina.dll` is third-party Regina and is not signed.

Signing does not mean every warning is gone. Windows SmartScreen or Defender may still do a one-time cloud check the first time you run `pipe.exe`. Some antivirus products still treat a new program they have not seen before as suspicious. That does not by itself mean the file is harmful, and it does not by itself mean the file is safe.

You can check that the zip you downloaded is the one published with the release:

1. From the GitHub Release page, download `pipe-windows-x64-<version>.zip` and the matching `.zip.sha256` file. The same zip is also published as `pipe-windows-x64.zip` (and `pipe-windows-x64.zip.sha256`), with no version in the name, so a latest-release link can stay stable.
2. In PowerShell, in the folder that holds both files:

```powershell
Get-FileHash .\pipe-windows-x64-v0.1.6.zip -Algorithm SHA256
Get-Content .\pipe-windows-x64-v0.1.6.zip.sha256
```

The 64-character hex digest should match. Letter case does not matter. The same check works for `pipe-windows-x64.zip` and `pipe-windows-x64.zip.sha256`.

3. If you use GitHub's CLI, you can also check the build provenance attestation for that zip:

```powershell
gh attestation verify .\pipe-windows-x64-v0.1.6.zip --repo portable-pipelines/portable-pipelines
```

If you would rather not run a pre-built binary, clone this repository and build `pipe` from source with `cargo build --release` (see [Build and run](#build-and-run) above).

If a vendor still flags the file after the hash matches, please report a false positive to that vendor and include the SHA-256. You are also welcome to open a discussion or issue here so we know which product complained. We cannot promise a particular scanner result.

## Quick examples

```text
pipe --version
pipe "literal hello| console"
pipe "< notes.txt | locate /TODO/ | console"
pipe "disk notes.txt | locate /TODO/ | console"
pipe "literal xx | change /xx/ /yy/ | > notes.out"
pipe "literal xx | change /xx/ /yy/ | console"
pipe "command echo hi | console"
pipe "examples/emit.rexx a b c d | take 2 | drop last 1 | strip | console"
pipe "examples/emit.py a b c | examples/upper.py | console"
pipe "disk examples/lines.txt | take 20 | nlocate /x/ | strip | console"
pipe "(ENDCHAR ?) literal ax|literal by|literal az | L: locate /a/ | console ? L: | console"
pipe "< examples/orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
```

A dollar sign followed by a field name, such as `$qty`, is the value of that field. `$books.0` indexes an array. On Linux and macOS, swap the double quotes around the specification for single quotes. Reference: [docs/json-and-fields.md](docs/json-and-fields.md). Design notes: [docs/design/json-rows.md](docs/design/json-rows.md).

### TRACE (dispatcher debug)

```text
pipe --trace "literal hello| console"
pipe "(TRACE) literal hello| console"
```

TRACE lines go to stderr (`PIPE TRACE: …`) and show stage start/end, READ/WRITE (with a short preview), COMMIT, SHORT, EOF, and CALLPIPE enter/exit.

### Error context

When a stage fails (scan, commit-time stream checks, or runtime), stderr keeps the existing `PIPE: …` primary line and adds the CMS default-MSGLEVEL context lines (Author’s Edition 1.1.11 messages 1 and 3; message 4 when `NAME` is set; message 2 for `CALLPIPE` / `ADDPIPE`):

```text
PIPE: PICK: secondary input stream must not be connected
... Issued from stage 3 of pipeline 1
... Running "PICK 1.1 == /B/"
```

Stages and pipelines are numbered from 1. Label-only references (`a:`) occupy a slot in that pipeline but do not create a new stage; a later `b:` that connects the secondary input of `b: PICK` still reports the **definition** (`b: PICK` as stage 3 of pipeline 1). Spec-wide syntax errors (unclosed `(…)` options, empty specification) have no stage and stay a single line. This port does not print FPL message numbers.

### REXX stages

Write a `.rexx` filter that uses pipeline subcommands:

```rexx
/* upper.rexx — uppercase each record (quote subcommands for Regina/IBM) */
DO FOREVER
  'READTO LINE'
  IF RC = 12 THEN LEAVE
  'OUTPUT' TRANSLATE(LINE)
END
```

```text
pipe "literal hello | examples/upper.rexx | console"
pipe "examples/emit.rexx apple banana apricot | examples/filter.rexx ap | console"
pipe "examples/emit.rexx a b c d | examples/take.rexx 2 | console"
```

More filters (prefix, fields, chop, wrap, CALLPIPE, …) live under [`examples/`](examples/README.md). The harvested developer catalog is [`docs/examples-reference.md`](docs/examples-reference.md).

Supported REXX pipeline commands (IBM names): `READTO`, `PEEKTO`, `OUTPUT`, `CALLPIPE`, `ADDPIPE`, `SHORT`, `SELECT`, `COMMIT`, `ADDSTREAM`, `BEGOUTPUT`, `EOFREPORT`, `GETRANGE`, `ISSUEMSG`, `MAXSTREAM`, `MESSAGE`, `NOCOMMIT`, `RESOLVE`, `REXX`, `SCANRANGE`, `SCANSTRING`, `SETRC`, `SEVER`, `STAGENUM`, `STREAMNUM`, `STREAMSTATE`, `SUSPEND`. Live CALLPIPE streams (loans) for subset REXX, PIPCMD, and a Regina helper, including STEM and VAR. ADDPIPE adds a specification to the running set (insert-between) so the caller keeps reading and writing. SELECT, ADDSTREAM, and STREAMNUM accept a stream name as well as a number; FANOUT and FANIN take identifier lists (`FANOUT LEFT RIGHT`). Connectors accept `*.input.NAME:` and `*.output.NAME:`. See [docs/STATUS.md](docs/STATUS.md).

**REXX engines**
1. If you have **Regina** installed (and `regina.dll` / `libregina.so` / `libregina.dylib` is discoverable), `.rexx` / `.rex` stages run through real Regina with ADDRESS `PIPELINE` in a helper process (the same `pipe` binary). Set `PIPE_REGINA_INPROC=1` for the old in-process drain path.
2. Otherwise an embedded **subset** interpreter is used automatically.

Prefer the `.rexx` extension (Regina’s usual default); `.rex` is accepted too.

Discovery: set `PIPE_REGINA` or `REGINA_HOME` to the install/DLL path, or put the library on `PATH`. Debian/Ubuntu also ships `libregina.so.3` under `/usr/lib/<triplet>` (e.g. `x86_64-linux-gnu`); that multiarch dir is searched.

**Installing Regina (development)**

```bash
# Linux (Debian/Ubuntu) — shared library + regina/rexx binaries
sudo apt-get update && sudo apt-get install -y regina-rexx libregina3-dev

# macOS (Homebrew)
brew install regina-rexx
```

On Windows, install Regina or use the packaged `regina.dll` next to `pipe.exe` ([docs/packaging.md](docs/packaging.md)).

### Python stages

Write a `.py` program that reads records from its input and writes records to its output. Use it by naming the file in the pipeline, just as you do with a REXX stage. Each Python stage runs as its own Python 3.10 or later process, and REXX and Python stages can sit side by side in one pipeline.

`pipe` makes the `pipelines` helper module available to each stage for you, so you don't set `PYTHONPATH` yourself. It looks in these places in order: `PIPE_PYTHONPATH` if set, then a `pipelines` folder next to the executable (Windows zip), then `crates/pipe-python/python` from this source tree via a compile-time path when that directory still exists on disk. If none is found, the stage fails and lists where it looked.

```text
pipe "literal hello | examples/upper.py | console"
pipe "examples/emit.py apple banana | examples/upper.py | console"
pipe "examples/emit.rexx a b c | examples/upper.py | console"
pipe "examples\webget.py https://www.gutenberg.org/cache/epub/1342/pg1342.txt | locate /Darcy/ | examples\wordfreq.py 15 | console"
```

Interpreter discovery (first hit wins): `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`. Older than 3.10 fails the stage with a message that names the version found. Set `PIPE_PYTHON` to a virtual environment's `python.exe` to use that interpreter. Packages installed with `pip` are importable from stage scripts.

`examples/webget.py` uses `truststore` when installed so Python trusts the Windows certificate store behind HTTPS-inspecting antivirus or proxies. If `urllib` fails with `CERTIFICATE_VERIFY_FAILED` or "self-signed certificate in the certificate chain":

```text
py -m pip install truststore
```

## An HTML table from Wikipedia

Wikipedia publishes a table of U.S. states and territories by population.
`HTTP` fetches the page. `HTMLTABLE` turns the first table into one record
per row and prints the ten largest states.

Windows, from the folder that contains `pipe.exe`:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | htmltable | zone 1.1 verify /0123456789/ | take 10 | spec fieldseparator tab field 1 1.4 right field 2 strip 7 field 3 23.12 right field 4 37.12 right field 5 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
```

```text
Rank  State              2025 est.   2020 census Seats
   1  California        39,355,309    39,538,223    52
   2  Texas             31,709,821    29,145,505    38
   3  Florida           23,462,518    21,538,187    28
   4  New York          20,002,427    20,201,249    26
   5  Pennsylvania      13,059,432    13,002,700    17
   6  Illinois          12,719,141    12,812,508    17
   7  Ohio              11,900,510    11,799,448    15
   8  Georgia           11,302,748    10,711,908    14
   9  North Carolina    11,197,968    10,439,388    14
  10  Michigan          10,127,884    10,077,331    13
```

The numbers are from 30 November 2026. Wikipedia updates the table, so a
later run can print different counts. The full walkthrough, two more
pipes, and a compact table you can read without a network are in
[examples/wikipedia-population/README.md](examples/wikipedia-population/README.md).

## Workspace layout

| Crate | Role |
|---|---|
| `pipe-core` | Records, streams, coroutine dispatcher, `StageCtx` |
| `pipe-parser` | PIPE specification scanner/parser |
| `pipe-stages` | Built-in stages + runner |
| `pipe-rexx` | REXX bridge + subset interpreter |
| `pipe-python` | Python stage host (out-of-process interpreter) |
| `pipe-cli` | `pipe` binary |

## Tests

```bash
cargo test --workspace
```

How to require Regina and Python 3.10+ (so a missing install fails instead of falling back or skipping) is in [CONTRIBUTING.md](CONTRIBUTING.md). Compat golden cases live in `tests/compat/`.

## License

MIT OR Apache-2.0, at your option. See [LICENSE](LICENSE), [LICENSE-MIT](LICENSE-MIT), and [LICENSE-APACHE](LICENSE-APACHE).

## Contributing

Build, test, and Cursor notes for people working from a clone are in [CONTRIBUTING.md](CONTRIBUTING.md). Maintainers who are cutting a GitHub Release should read [docs/releasing.md](docs/releasing.md) first. Merging ordinary work does not publish.

## Trademarks

CMS Pipelines and z/VM are trademarks of IBM. This project is not affiliated with or endorsed by IBM.
