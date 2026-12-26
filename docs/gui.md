# The Portable Pipelines GUI

This is a long, friendly guide to `pipe --gui`: the Portable Pipelines
GUI. It is written for a pipelines user who is opening the window for
the first time and wants to *watch records move*.

The GitHub Release includes `pipe-gui` next to `pipe`. From the unpacked
folder:

```text
pipe --gui
pipe --gui somefile.pipe
```

On Windows, from that folder: `pipe --gui`. `pipe --gui` looks for
`pipe-gui` in the same folder as `pipe`; it does not search PATH.

It is a native desktop window. Records start moving when you press
**Run** or **Step one record**. Quit and the window close box abort
the session.

The window looks the same on Windows, macOS, and Linux.

## How this guide is laid out

1. This page: what the window is, how to launch it, a map of the chrome,
   and the one idea that makes everything else make sense.
2. [A first pipeline](gui/first-pipeline.md): a gentle tutorial. You
   paste three fruits, filter with LOCATE, press Step, then Run, and
   watch apple and apricot go through while banana is discarded.
3. [Worked walkthroughs](gui/walkthroughs.md): a multi-stream pipeline
   so secondary connections show; SORT so buffering shows; a Python
   (and REXX) stage so script info and **View script file** show; CSV
   and the marina example so a real spreadsheet of fields shows.
4. [Reference](gui/reference.md): every pane, button, mouse gesture,
   keyboard shortcut, mark, hover peek, and Records grid, in one place.
5. [Glossary](gui/glossary.md): every mark, badge, heading, and status
   word the window paints.
6. [FAQ and troubleshooting](gui/faq.md): “why does this stage show
   zzz?”, renderer / Remote Desktop notes, and the usual first-day
   snags.

If you only have twenty minutes, read this page and the first-pipeline
tutorial. Come back to the walkthroughs when you want secondary streams,
SORT, or a `.py` stage under the microscope.

The same topics in shorter form live in the
[v0.2.0 release notes](release-notes-v0.2.0.md). JSON fields and CSV —
what the spreadsheet columns actually *mean* — are taught in
[JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets](json-and-fields.md).

## The one idea

A pipeline is stages connected by `|`. A record is written by one
stage and read by the next. Delay, filters, SORT, and a secondary
output are all consequences of that connector.

The GUI is a picture of that connector:

- Each box is a stage.
- Each line is one stream connecting a writer to a reader.
- A number on the left of a box (`→ 3`) is how many records that stage
  has **read**.
- A number on the right (`2 →`) is how many it has **sent**.
- An hourglass (<img src="gui/images/marks/waiting.png" alt="hourglass waiting mark" height="16">)
  on a line means a record is sitting there, waiting to be read.
- 💤 on a box means the stage is alive and has nothing to read yet.
- A green check (✓) means that stage has finished.
- A violet stack (<img src="gui/images/marks/holding.png" alt="violet buffering stack mark" height="16">)
  means the stage is **buffering**: it has read records and is holding
  them until it is ready to send (SORT and BUFFER do this).
- A grey-red down-arrow (↓) means a record was discarded instead of sent
  (LOCATE’s non-match, when you left the secondary output unconnected).
- A gold border on a box means that stage warned: a `$field` it used
  was not on the record. Records and Console show the message; Source
  and the Properties operands line squiggle the operand.

Those marks are painted shapes, so they stay readable. The one-line
legend at the bottom of the window is the same vocabulary.

![The empty GUI: Source on the left, the stage palette, an empty graph, Properties on the right, Records underneath, Console at the bottom, and a Marks legend.](gui/images/empty.png)

*Just after `pipe --gui`, before any specification. The Palette lists
six groups (device drivers is open here). Drag a stage from the
palette, paste a specification, or open a file.*

![Dragging locate near a LITERAL box: the output connection point lights up gold, and a ghost locate box follows the pointer.](gui/images/palette-drag.png)

*As the dragged stage nears another, the nearest connection point
lights up. Drop there to wire stream 0. Source already shows the
stages you have placed (`literal apple`).*

![Dragging locate onto the connection between LITERAL and CONSOLE: that connection lights up gold.](gui/images/palette-splice.png)

*Drop onto a connection to splice the new stage in between. Neighbors
shift to make room. Source becomes a one-line pipe (`literal apple |
locate | console`).*

![Wiring LOCATE’s unmatched output to HOLE: both connection points and the HOLE box light up gold, with a Release to connect hint on the gold line, and Source shows ENDCHAR and a label.](gui/images/multistream-wire.png)

*Press a connection point and drag to another stage. Release on the
point or on the box. Source writes the label and `(ENDCHAR ?)`.*

![After deleting LOCATE from a three-stage pipe: LITERAL reconnects to CONSOLE.](gui/images/delete-reconnect.png)

*Delete a stage that has one input and one output: those ends join, and
Source updates.*

![After splicing locate between literal and console: the console box has moved right to leave a gap.](gui/images/tidy-splice.png)

*A splice shifts the stages to the right on that row so the new box
has room.*

![Before the layout fix: LOCATE’s unmatched labels pile up and the next stage sits on top of the box.](gui/images/john-locate-before.png)

*A one-line pipe (`literal hello | literal bleh | locate bleh | console`)
after wiring LOCATE’s unmatched output, before the spacing fix.*

![After the layout fix: HOLE sits on its own row, CONSOLE has a gap, and unmatched is labeled once on the connection.](gui/images/john-locate-after.png)

*The same pipe after the fix. Secondary streams take their own row,
connection-point words are not repeated, and stage names stay readable.*

![The same LOCATE unmatched pipe in vertical layout: stages stack top to bottom and HOLE sits in a column to the side.](gui/images/john-locate-vertical.png)

*The same pipe with **Layout: Vertical**. The primary stream reads down
the page; unmatched branches to the side.*

![Six stages dropped one after another (LITERAL, DUPLICATE, NOTINSIDE, LOCATE, PICK, CONSOLE) stay in a readable row.](gui/images/john-drops-horizontal.png)

*Dropping stages one after another no longer piles boxes on top of each
other. Names stay in full; unused unmatched sits on LOCATE without
covering the next stage.*

![The same six dropped stages in vertical layout.](gui/images/john-drops-vertical.png)

*The same sequence with **Layout: Vertical**.*

## Launch

Unpack the GitHub Release so `pipe` and `pipe-gui` sit in the same
folder, then:

```text
pipe --gui
pipe --gui examples/marina/to-csv.pipe
```

Windows (cmd):

```bat
pipe --gui
pipe --gui examples\marina\to-csv.pipe
pipe --gui "docs\my file.pipe"
```

`--gui` is parsed before the rest of the argv is joined, so a quoted
path with spaces is one file. Working directory is the folder you
launched from. Relative paths in the pipeline
(`examples\marina\vessels.jsonl`) resolve from that folder unless you
change **working directory** in the window and press Run again.

The window title and taskbar use the Portable Pipelines site logo
(the same mark as https://portable-pipelines.github.io).

`pipe` prints `PIPE: starting …` before it waits for the window. If the
window fails to appear, that same console prints the GUI exit status
and a plain-language renderer error.

The default is `--renderer auto`: wgpu first (Direct3D 12, Vulkan,
Metal, or GL), then OpenGL via glow. `--renderer wgpu`, `--renderer
glow`, or `PIPE_GUI_RENDERER` (`auto`, `wgpu`, or `glow`) force one
backend. The flag wins over the environment variable.
`pipe --gui --renderer glow` is forwarded to `pipe-gui`; it is not
treated as pipeline text.

Renderer flags also live in the [reference](gui/reference.md#renderer)
and the
[FAQ](gui/faq.md#troubleshooting-the-window-does-not-open). Building
from a clone is in [CONTRIBUTING.md](../CONTRIBUTING.md).

If the window does not open, go to
[FAQ and troubleshooting](gui/faq.md#troubleshooting-the-window-does-not-open).

## A map of the window

From the top:

**Title row.** “Portable Pipelines”, then **Edit**, then **View**. On the right:
**Open**, **Save**, **Save as**, **Copy as Mermaid**, **Quit**. Open and Save as start in
the last folder a `.pipe` was opened or saved (the open file’s
folder if one is already loaded). **Copy as Mermaid** puts the pipe
currently shown onto the clipboard as Mermaid flowchart text, fenced
so GitHub can render it. Horizontal layout is left to right; Vertical
is top to bottom. **Edit** has **Undo** and **Redo**, named for the
last graph change (for example **Undo Connect** or **Redo Move
LOCATE**). They stay greyed until there is something to undo or redo.
**View** lists every pane so you can close or reopen one, and
**Reset layout** restores the default arrangement.

**File row.** The path, or `untitled`, with `• unsaved` when the
text differs from disk. Then **working directory** and **Change**.
Then `newlines LF` or `newlines CRLF`, and `UTF-8 BOM` when a BOM is
present.

**Run row.**

![The Run row: Run, Pause, Step one record, Stop, Fit, Auto layout, Zoom, Right-angle edges, Show records, and the Idle status.](gui/images/toolbar.png)

- **Run** starts (or continues) a live session. After Finished or Stop
  it reads **Run again** and starts over from the top.
- **Pause** pauses at the next stage read, write, or short.
- **Step one record** starts the session if needed, then takes one
  record cycle. During a live Run it pauses at the next record. After
  Finished or Stop it reads **Step again** and starts over with one
  record.
- **Stop** ends the session. Already-written host files stay written.
- **Restart** starts a new session from the top without running it.
  Source and layout stay; marks, counts, and Records reset.
- **Fit** recenters the camera.
- **Auto layout** places stages with the automatic layout and fits.
  A dragged stage keeps its place for this session; Open and **Auto
  layout** place them again. Positions are not written to the file.
- **Zoom −** / **Zoom +** and a percent. The mouse wheel scrolls the
  pane under the pointer (Shift+wheel scrolls the graph sideways).
  You do not need to click first. Ctrl+wheel (⌘+wheel on macOS)
  zooms on the pointer. A touchpad two-finger scroll pans; pinch zooms.
- **Right-angle edges** (on by default): connections bend in the
  gutter between stages. Parallel long connections each take their
  own track, a grid cell apart, so they stay visible. A secondary
  stream’s feed drops from the writing stage’s output. The route stays
  short; it does not loop around a block of stages or pass through a
  box when a straight or simple bend will do.
- **Layout: Horizontal / Vertical** (Horizontal by default): Horizontal
  reads left to right, with a secondary stream on its own row under the
  stage that writes it. Vertical reads top to bottom, one stage per
  row, with a secondary stream in its own column beside the stage that
  writes it, and connection points on the top and bottom of each box.
  **Auto layout** and dropping, splicing, wiring, or deleting all use
  this choice. The choice is remembered the next time you open the
  window.
- **Show records**: **In Records pane** (default) or **On the graph**.
  The choice is remembered the next time you open the window. **On the
  graph** keeps grids on the hover card; Records becomes a short hint.
- A status word on the right: Idle, Running, Paused, Ended, Stopped, or
  Failed.

A hint sits next to the checkbox: *Drag a stage to move it. Wheel
scrolls the pane under the pointer; Ctrl+wheel zooms. Drag empty canvas to pan.*

The title row and the Marks legend stay put. Source, Palette, the
graph, Properties, Records, and Console and messages are dockable.
Drag a tab to another edge, into a tab group, or out to float it.
Drag the splitters to resize. Unpin a pane to auto-hide it to an edge
strip; click or hover the label to slide it out, then **Pin** to dock
it again. The graph cannot be closed. Closed panes come back from
**View**. The arrangement is remembered in `gui.json`.

![The default pane layout.](gui/images/layout-default.png)

*First launch: Source, Palette, the graph, and Properties across the
top, Records and Console and messages below.*

**Palette** (beside Source). Six groups from the stage catalog: device
drivers, selection, filters and reformatting, multistream, my REXX and
Python stages, and my pipes. Headings start collapsed; click to expand
(this session only). Drag a stage onto the empty graph to start
a pipe. Drag it near another stage to light up a connection point and
wire them. Drop it on a connection to splice it in between; neighbors
on that row shift to make room. Press a connection point and drag to
another stage to wire a secondary stream; you can release on the point
or on the box. Source writes a one-line pipe, or labels and
`(ENDCHAR ?)` when a secondary stream is used. **Edit → Undo** (Ctrl+Z,
or ⌘Z on a Mac) takes the last of those graph changes back. **Redo**
(Ctrl+Y or Ctrl+Shift+Z) puts it forward again. While you are typing
in Source or Properties, those keys stay with the text field.

**My REXX and Python stages** lists the `.rexx`, `.rex`, and `.py`
files in your scripts folder. The default folder is
`C:\Users\<user>\pipes` on Windows and `~/pipes` on macOS and Linux.
**Change folder** picks a different folder and remembers it.
`--scripts-folder` sets the folder for this session only. Drop a row
onto the graph and Source gets a path to that file, written relative
to the **working directory** with `/` separators, so a saved `.pipe`
can run on another system. `pipe` resolves that path from the working
directory when you Run. A path with a space, a `|`, or a quote cannot
be a stage verb. **My pipes** is empty until a later release.
Positions stay for the session; **Auto layout** on Open or on the
button.

![The Palette with My REXX and Python stages expanded, listing scripts from the My scripts folder.](gui/images/my-scripts-palette.png)

**Source** (left). The specification is authoritative. The graph is
drawn from it. Selecting a stage highlights that stage's text in
Source. A long one-line pipe wraps to the pane width; when it is
taller than the pane, Source scrolls (wheel and a bar) and keeps the
selected stage's text in view. An edit while
Run or Step is live stops the run; the next Run or Step starts from
the beginning. If the text does not parse, the last valid graph stays
on screen and the error is underlined in Source. The message sits on
its own wrapping line under the editor; hover the squiggle for the
same text. Operand checkers for a first batch of common stages use
the same squiggle.

**Properties** (right). The selected stage’s operands (one line, as in
Source), catalog syntax and help, and display names for numbered
connection points. Editing operands patches Source; renaming a
connection-point word is for this session only. After records have
flowed, a `$field` that was not among the fields seen on input is
squiggled here the same way as in Source
(`no field owner_i in the input; did you mean owner_id?`).

**Graph** (center). Stage boxes, connections, in/out badges, and marks.
Unused catalog connection points are hollow. Drag from the palette to
place stages; connection points light up as you near them. Press a
connection point — it lights up as you hover — and drag to another
stage to connect a stream. Release on the point or anywhere on the
box. A drop on empty canvas cancels. Delete a stage and, when the join
is unambiguous, its input reconnects to its output.

**Records** (under the graph). With **Show records** set to **In Records
pane** (the default), this is the home for record grids. A run summary
when nothing is selected; the spreadsheet for a stage or connection
when you click it. Hover is a short peek (name, full clause, status,
counts) with the hint *Click to see records below.* **On the graph**
puts those same grids on the hover card only; Records collapses to a
short hint. Switch back to **In Records pane** to see the grids here
again. **Hide** closes the Records pane so the graph has more room.
Reopen it from **View**. **About this pipeline** (collapsed) names
scripts and files in plain language.

**Console and messages** (bottom). CONSOLE output is captured here.
CONSOLE stdin is refused (treated as end of file) so the window cannot
block on a hidden terminal. Right-click the pane and choose **Clear**,
or press **Clear** in the header, to empty what is shown.

**Marks** (very bottom). The legend. **Show words** / **Hide words**
toggles the labels next to the icons.

![The Marks legend: waiting, idle, in, out, discarded, buffering, done.](gui/images/legend.png)

*The always-visible legend. Hover a mark for a one-line tooltip.*

## What to do first

1. Unpack the download so `pipe` and `pipe-gui` sit in the same folder.
2. Open the window with `pipe --gui`.
3. Follow [A first pipeline](gui/first-pipeline.md) with three fruits
   and LOCATE. You will press **Step one record** once, then **Run**,
   and read the in/out badges (`→ N` / `N →`) and the discard down-arrow (↓).
4. When you want secondary streams, SORT, or a `.py` stage, use the
   [walkthroughs](gui/walkthroughs.md).

You can also open a file:

```bat
pipe --gui examples\marina\to-csv.pipe
```

```bash
pipe --gui examples/marina/to-csv.pipe
```

The graph will fill in. Press **Run** when you are ready to write
`examples/marina/out/*.csv`.

Python and REXX stages are files you write (`examples\upper.py`). The
box shows the file name and the language. **View script file** reads
the file from the working directory.

File stages take a host path (`notes.txt`, `examples\orders.csv`).
CONSOLE in this window captures output.

## Where the rest of the docs live

| Page | What it is |
|---|---|
| [A first pipeline](gui/first-pipeline.md) | Tutorial. Three fruits and LOCATE. |
| [Walkthroughs](gui/walkthroughs.md) | Secondary streams, SORT, Python/REXX, CSV, marina. |
| [Reference](gui/reference.md) | Every control, in one place. |
| [Glossary](gui/glossary.md) | Every mark, badge, and label. |
| [FAQ and troubleshooting](gui/faq.md) | Why zzz, why Step prepares, renderer notes. |
| [JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets](json-and-fields.md) | What `$amount` and the spreadsheet columns mean. |
| [STATUS](STATUS.md) | Which built-in stages work today. |
| [examples/README](../examples/README.md) | Copy-paste pipelines from the command line. |
