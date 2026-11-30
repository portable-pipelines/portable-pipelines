# Portable Pipelines 0.4.0

This release puts your own REXX and Python stages on the Palette, lets
you rearrange the GUI panes, and adds stages that fetch a web page and
read HTML. `HTTP` makes a request. `HTMLTABLE` turns a table into
records. `UNTAG`, `HTMLDECODE`, and `HTMLENCODE` strip tags and convert
character references. The Wikipedia population example fetches the U.S.
states table and prints the ten largest. `pipe --gui` is the same
window. `pipe --version` prints `pipe 0.4.0`. The download is still
`pipe` and `pipe-gui`, plus examples, docs, and (on Windows) Regina.

## What this means for you

- Keep your `.rexx`, `.rex`, and `.py` files in one folder. The GUI
  lists them under **My REXX and Python stages**. Drop a row onto the
  graph, onto a connection point, or onto a connection to splice, the
  same way as a built-in stage. Source gets a path relative to the
  working directory, with `/` separators, so a saved `.pipe` can run on
  another system.
- The default folder is `C:\Users\<user>\pipes` on Windows and
  `~/pipes` on macOS and Linux. Press **Change folder** to pick a
  different one; that path is remembered in `gui.json`.
  `--scripts-folder` sets the folder for this session only. Hover a
  row for its first comment line and the full path. After a run,
  **View script file** in Records, or on the stage’s context menu,
  reads the file from disk. A path with a space, a `|`, or a quote
  cannot be a stage verb, so choose a folder without spaces. **My
  pipes** is still an empty heading.
- Drag a pane’s tab to another edge, onto another tab to make a group,
  or off the window to float it. Drag the splitters to resize. Close a
  pane from its tab or under **View**. **View** reopens a closed pane.
  The graph cannot be closed. Right-click a tab and choose **Unpin
  (auto-hide)** to collapse that pane to an edge strip; **Pin** docks
  it again. The arrangement is stored in `gui.json` and restored the
  next time you open the window.
- **View → Reset layout** restores the default arrangement: Source,
  Palette, the graph, and Properties across the top, Records and
  Console below. That change applies at the start of the next frame,
  so on Windows the window stays open.
- `HTTP GET` with a URL, as the first stage, fetches that page.
  `LINES` writes each line of the body as a record. Later in a
  pipeline, `HTTP` makes one request per input record. Secrets come
  from `HEADER key ENV variable` and `BEARER ENV variable`.
- `HTMLTABLE` reads HTML and writes one record per table row, with a
  tab between the cells. The default is the first table. `UNTAG`
  removes tags. `HTMLDECODE` turns character references into
  characters. `HTMLENCODE` writes `&`, `<`, `>`, quotes, and
  apostrophes as the matching references. The user page is
  [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/html-text.md).
- From Command Prompt, in the folder that holds `pipe.exe`, this
  pipeline fetches the Wikipedia states-by-population page and prints
  the ten largest states. It is one command. Wikipedia updates the
  table, so a later run can print different counts.

  ```text
  pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | htmltable | zone 1.1 verify /0123456789/ | take 10 | spec fieldseparator tab field 1 1.4 right field 2 strip 7 field 3 23.12 right field 4 37.12 right field 5 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
  ```

  On Linux and macOS, from the unpacked folder, run the same pipeline
  with `./pipe` and the same double-quoted line.

  Output from 30 November 2026:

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

  The walkthrough, including states that lost people and a CSV of all
  fifty, is
  [examples/wikipedia-population/](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/examples/wikipedia-population/README.md).
  To reshape a local copy instead of fetching the page, write
  `< examples/wikipedia-population/table.html` in place of
  `http get … lines`.

User guide (tutorial, walkthroughs, reference, glossary, FAQ):
[docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/gui.md).

## What's new

- The Palette lists your `.rexx`, `.rex`, and `.py` files under **My
  REXX and Python stages**, from a scripts folder you keep.
- Panes can be resized, docked, grouped in tabs, floated, auto-hidden,
  closed, and reopened. **View → Reset layout** restores the default,
  and that change applies on the next frame so the window stays open.
- After the window is already open, a panic is shown once. **Auto** no
  longer treats that as wgpu failing to start, and does not relaunch
  with glow.
- The `HTTP` stage fetches a URL, or one URL per input record.
- `UNTAG`, `HTMLDECODE`, and `HTMLENCODE` strip markup and convert
  HTML character references.
- `HTMLTABLE` turns an HTML table into records.
- The Wikipedia population example fetches the U.S. states table with
  `HTTP GET … LINES` and `HTMLTABLE`.

## Downloads

| File | Platform |
|---|---|
| [`pipe-windows-x64-v0.4.0.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.0/pipe-windows-x64-v0.4.0.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64-v0.4.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.0/pipe-linux-x86_64-v0.4.0.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64-v0.4.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.0/pipe-macos-arm64-v0.4.0.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64-v0.4.0.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.0/pipe-macos-x86_64-v0.4.0.tar.gz) | macOS on Intel (x86_64) |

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

1. From the GitHub Release page, download `pipe-windows-x64-v0.4.0.zip`
   and the matching `.zip.sha256` file. `pipe-windows-x64.zip` is the
   same zip under a stable name, with its own `.sha256` file.
2. In Command Prompt, in the folder that holds both files:

   ```text
   certutil -hashfile pipe-windows-x64-v0.4.0.zip SHA256
   type pipe-windows-x64-v0.4.0.zip.sha256
   ```

   The 64-character hex digest should match. Letter case does not
   matter. The same check works for `pipe-windows-x64.zip`.
3. If you use GitHub's CLI, you can also check the build provenance
   attestation for that zip:

   ```text
   gh attestation verify pipe-windows-x64-v0.4.0.zip --repo portable-pipelines/portable-pipelines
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
tar -xzf pipe-linux-x86_64-v0.4.0.tar.gz
cd pipe-linux-x86_64
./pipe --version
./pipe --gui
./pipe --gui examples/marina/to-csv.pipe
./pipe --gui --scripts-folder "$HOME/pipes"
```

`pipe-linux-x86_64.tar.gz` unpacks into the same `pipe-linux-x86_64` folder. Each tarball unpacks into a folder named after the platform, such as `pipe-macos-arm64`.

**macOS note:** macOS may refuse to open `pipe` the first time because it was downloaded from the internet. If that happens, run this once from the unpacked folder: `xattr -r -d com.apple.quarantine .` (add `sudo` in front only if it reports a permissions error). Then `./pipe` runs normally.

To check which version you have, run `pipe --version` (`pipe.exe --version` on Windows). It prints `pipe 0.4.0`.

To run `pipe` from any directory, add its folder to your `PATH`.

## Requirements

- **Python stages** need Python 3.10 or later on the machine. `pipe` looks for `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`.
- **REXX stages** on Windows use the bundled Regina. On Linux and macOS, install Regina if you want `.rexx` stages to run through real Regina; otherwise they use the embedded subset interpreter.
- **The GUI** needs a working display. wgpu uses Direct3D 12 on Windows when it can. See [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/gui.md).
- **HTTP** needs a network. Secrets are read from environment variables (`HEADER key ENV variable`, `BEARER ENV variable`), not from literals in the specification.

## More

- Portable Pipelines GUI: [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/gui.md)
  (tutorial, walkthroughs, reference, glossary, FAQ)
- HTML tags, character references, and tables: [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/html-text.md)
- Talking to the outside world (`HTTP`): [docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/outside-world.md)
- Wikipedia population example: [examples/wikipedia-population/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/examples/wikipedia-population/README.md)
- What works today: [docs/STATUS.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/STATUS.md)
- JSON rows and CSV: [docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/docs/json-and-fields.md)
- Changes: [CHANGELOG.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/CHANGELOG.md)
- Examples: [examples/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.0/examples/README.md)

Thank you for trying Portable Pipelines.
