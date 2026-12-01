# Portable Pipelines 0.4.1

This is a GUI follow-up on 0.4.0. Connecting stages on the graph is
easier, the painted connection-point circles sit a little smaller on
the boxes, and you can undo and redo those edits. Command-line `pipe`
is unchanged. `pipe --version` prints `pipe 0.4.1`. The download is
still `pipe` and `pipe-gui`, plus examples, docs, and (on Windows)
Regina.

## What this means for you

- Press a connection point and drag toward another stage. The nearest
  point lights up as you hover, before you press. The grab area stays
  large when you Fit the graph.
- Release on a connection point, or anywhere on the other stage’s box,
  to connect. An output drag uses the first free input on that box; an
  input drag uses the first free output.
- A drop on empty canvas cancels. Existing connections stay as they
  are.
- The painted circles are a little smaller now (about 9 pixels idle,
  about 12 when lit) so they sit more neatly on the boxes. Pressing,
  snapping, and dropping on a box are unchanged.
- **Edit** sits next to **View**. **Undo** names the last graph change,
  for example **Undo Connect** or **Undo Move LOCATE**. **Redo** names
  the change it would put back. They stay greyed until there is
  something to undo or redo.
- Ctrl+Z undoes. Ctrl+Y or Ctrl+Shift+Z redoes. On a Mac those keys
  use ⌘. While you are typing in Source or in Properties, those keys
  stay with the text field.
- The window keeps about a hundred of those steps. A new edit after
  undo forgets the redo list. Typing in Source or in Properties joins
  the same list when you leave that field, as one step.

User guide (tutorial, walkthroughs, reference, glossary, FAQ):
[docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/gui.md).

## What's new

- Connecting stages on the graph is easier: the nearest point lights
  up on hover, a press stays large when you Fit, and you can release
  on a stage box as well as on a point.
- A missed drop on empty canvas cancels and leaves existing
  connections.
- Painted connection-point circles are a little smaller.
- Undo and redo for graph edits, with an **Edit** menu next to
  **View** that names the action, and the usual shortcuts.

## Downloads

| File | Platform |
|---|---|
| [`pipe-windows-x64-v0.4.1.zip`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.1/pipe-windows-x64-v0.4.1.zip) | Windows x64 (includes Regina REXX) |
| [`pipe-linux-x86_64-v0.4.1.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.1/pipe-linux-x86_64-v0.4.1.tar.gz) | Linux x86_64 |
| [`pipe-macos-arm64-v0.4.1.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.1/pipe-macos-arm64-v0.4.1.tar.gz) | macOS on Apple silicon (arm64) |
| [`pipe-macos-x86_64-v0.4.1.tar.gz`](https://github.com/portable-pipelines/portable-pipelines/releases/download/v0.4.1/pipe-macos-x86_64-v0.4.1.tar.gz) | macOS on Intel (x86_64) |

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

1. From the GitHub Release page, download `pipe-windows-x64-v0.4.1.zip`
   and the matching `.zip.sha256` file. `pipe-windows-x64.zip` is the
   same zip under a stable name, with its own `.sha256` file.
2. In Command Prompt, in the folder that holds both files:

   ```text
   certutil -hashfile pipe-windows-x64-v0.4.1.zip SHA256
   type pipe-windows-x64-v0.4.1.zip.sha256
   ```

   The 64-character hex digest should match. Letter case does not
   matter. The same check works for `pipe-windows-x64.zip`.
3. If you use GitHub's CLI, you can also check the build provenance
   attestation for that zip:

   ```text
   gh attestation verify pipe-windows-x64-v0.4.1.zip --repo portable-pipelines/portable-pipelines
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
tar -xzf pipe-linux-x86_64-v0.4.1.tar.gz
cd pipe-linux-x86_64
./pipe --version
./pipe --gui
./pipe --gui examples/marina/to-csv.pipe
./pipe --gui --scripts-folder "$HOME/pipes"
```

`pipe-linux-x86_64.tar.gz` unpacks into the same `pipe-linux-x86_64` folder. Each tarball unpacks into a folder named after the platform, such as `pipe-macos-arm64`.

**macOS note:** macOS may refuse to open `pipe` the first time because it was downloaded from the internet. If that happens, run this once from the unpacked folder: `xattr -r -d com.apple.quarantine .` (add `sudo` in front only if it reports a permissions error). Then `./pipe` runs normally.

To check which version you have, run `pipe --version` (`pipe.exe --version` on Windows). It prints `pipe 0.4.1`.

To run `pipe` from any directory, add its folder to your `PATH`.

## Requirements

- **Python stages** need Python 3.10 or later on the machine. `pipe` looks for `PIPE_PYTHON`, then `py -3` on Windows, then `python3`, then `python`.
- **REXX stages** on Windows use the bundled Regina. On Linux and macOS, install Regina if you want `.rexx` stages to run through real Regina; otherwise they use the embedded subset interpreter.
- **The GUI** needs a working display. wgpu uses Direct3D 12 on Windows when it can. See [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/gui.md).
- **HTTP** needs a network. Secrets are read from environment variables (`HEADER key ENV variable`, `BEARER ENV variable`), not from literals in the specification.

## More

- Portable Pipelines GUI: [docs/gui.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/gui.md)
  (tutorial, walkthroughs, reference, glossary, FAQ)
- HTML tags, character references, and tables: [docs/html-text.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/html-text.md)
- Talking to the outside world (`HTTP`): [docs/outside-world.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/outside-world.md)
- Wikipedia population example: [examples/wikipedia-population/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/examples/wikipedia-population/README.md)
- What works today: [docs/STATUS.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/STATUS.md)
- JSON rows and CSV: [docs/json-and-fields.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/docs/json-and-fields.md)
- Changes: [CHANGELOG.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/CHANGELOG.md)
- Examples: [examples/README.md](https://github.com/portable-pipelines/portable-pipelines/blob/v0.4.1/examples/README.md)

Thank you for trying Portable Pipelines.
