# Try these

You have `pipe`. These examples are small pipelines you can run right away.

To *watch* the same specification as a graph, run `pipe --gui` from the
unpacked folder (`pipe-gui` sits next to `pipe`). Guide:
[docs/gui.md](../docs/gui.md).

## Guided tour

Windows, from the folder that contains `pipe.exe`:

```text
powershell -ExecutionPolicy Bypass -File .\examples\run-examples.ps1
```

The script finds `pipe.exe` next to the `examples` folder, prints each pipeline, and runs it. You can start it from any current directory as long as you pass the path to the script.

Linux and macOS, from the folder that contains `pipe`:

```text
sh ./examples/run-examples.sh
```

## Copy and paste

Windows, from the folder that contains `pipe.exe`:

```bat
pipe "literal hello| console"
pipe "literal hello | examples\upper.rexx | console"
pipe "< examples\lines.txt | locate /todo/ | console"
pipe "literal hello | examples\upper.py | console"
pipe "examples\emit.py a b c | examples\upper.py | console"
pipe "(ENDCHAR ?) examples\emit.rexx apple banana apricot | L: locate /ap/ | console ? L: | examples\prefix.rexx miss= | console"
pipe "(end ?) < examples\users.txt | a: strfind /USER / | spec 1-* 1 / / next | j: juxtapose | console ? a: | j:"
pipe "(end ?) literal hello| a: fanout LEFT RIGHT | b: fanin LEFT RIGHT | console ? a: | elastic | b:"
pipe "(end ?) r: examples\named_streams.rexx | console ? r: | console"
pipe "literal ignored| examples\addpipe_demo.rexx | console"
pipe "literal one two three | split | instore reverse | outstore | console"
pipe "< examples\orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
pipe "parquet examples\orders.parquet | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
pipe "< examples\orders.csv | csv | parquet write orders-out.parquet | console"
pipe "arrow examples\orders.arrow | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
pipe "< examples\orders.csv | csv | arrow write orders-out.arrow | console"
pipe "sqlite examples\orders.db orders | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
pipe "< examples\orders.csv | csv | sqlite write orders-out.db orders | console"
pipe "excel examples\orders.xlsx | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
pipe "< examples\orders.csv | csv | excel write orders-out.xlsx | console"
pipe "gsheets YOUR_SHEET_ID | console"
pipe "gsheets https://docs.google.com/spreadsheets/d/YOUR_SHEET_ID/edit | console"
pipe "gsheets YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
pipe "gsheets YOUR_SHEET_ID KEYFILE C:\keys\sheets.json | console"
pipe "< examples\orders.csv | csv | gsheets write YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
pipe "< examples\orders.csv | csv | gsheets write YOUR_SHEET_ID APPEND TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
pipe "< examples\orders.csv | csv | gsheets write YOUR_SHEET_ID REPLACE KEYFILE C:\keys\sheets.json | console"
pipe "llm ollama:llama3.2 /List five fictional customers with city and total/ json | console"
pipe "< examples\reviews.csv | csv | llm azure:my-deployment /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
pipe "< examples\reviews.csv | csv | llm openrouter:anthropic/claude-sonnet-4 /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
pipe "llm openai:gpt-4o-mini /Say hello in one line/ key env OPENAI_API_KEY | console"
pipe "< examples\library.json | spec $books.0.title 1 | console"
pipe "< examples\library.json | json split $books | spec $title 1 | console"
pipe "< examples\libs.jsonl | pick $branch == /Harbor/ | json split $books | json collect $books | console"
pipe "< examples\catalog.json | json array | spec $customer 1 / / next $city next | console"
pipe "< examples\objects.json | json objects | spec $title 1 | console"
pipe "< examples\objects.json | json objects | take 10 | spec $title 1 | console"
```

A dollar sign followed by a field name, such as `$qty`, is the value of that field. `$books.0.title` is a 0-based array index. These Windows lines are for Command Prompt.

Replace `YOUR_SHEET_ID` with the ID from your spreadsheet URL (the long token between `/d/` and `/edit`). For a public read with no token and no key file, open Share in Google Sheets and choose Anyone with the link can view. That is the ordinary Share menu, not a special API option. `TOKEN ENV` and `KEYFILE` are for a private sheet and for every write. `REPLACE` is the default write; `APPEND` adds rows.

The `llm` lines need a model. Ollama on this machine needs no key. Azure needs `AZURE_OPENAI_API_KEY` and `AZURE_OPENAI_ENDPOINT`. OpenAI needs `OPENAI_API_KEY`. OpenRouter needs `OPENROUTER_API_KEY`. A live model writes its own text; the docs show the shape of the output.

In Command Prompt you can leave off the `.\`. A space before `|` becomes part of the record (a trailing blank), so the first example has no space before `|`.

Linux and macOS, from the folder that contains `pipe`:

```text
./pipe "literal hello| console"
./pipe "literal hello | examples/upper.rexx | console"
./pipe "< examples/lines.txt | locate /todo/ | console"
./pipe "literal hello | examples/upper.py | console"
./pipe "examples/emit.py a b c | examples/upper.py | console"
./pipe "(ENDCHAR ?) examples/emit.rexx apple banana apricot | L: locate /ap/ | console ? L: | examples/prefix.rexx miss= | console"
./pipe "(end ?) < examples/users.txt | a: strfind /USER / | spec 1-* 1 / / next | j: juxtapose | console ? a: | j:"
./pipe "(end ?) literal hello| a: fanout LEFT RIGHT | b: fanin LEFT RIGHT | console ? a: | elastic | b:"
./pipe "(end ?) r: examples/named_streams.rexx | console ? r: | console"
./pipe "literal ignored| examples/addpipe_demo.rexx | console"
./pipe "literal one two three | split | instore reverse | outstore | console"
./pipe '< examples/orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
./pipe 'parquet examples/orders.parquet | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
./pipe '< examples/orders.csv | csv | parquet write orders-out.parquet | console'
./pipe 'arrow examples/orders.arrow | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
./pipe '< examples/orders.csv | csv | arrow write orders-out.arrow | console'
./pipe 'sqlite examples/orders.db orders | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
./pipe '< examples/orders.csv | csv | sqlite write orders-out.db orders | console'
./pipe 'excel examples/orders.xlsx | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console'
./pipe '< examples/orders.csv | csv | excel write orders-out.xlsx | console'
./pipe 'gsheets YOUR_SHEET_ID | console'
./pipe 'gsheets https://docs.google.com/spreadsheets/d/YOUR_SHEET_ID/edit | console'
./pipe 'gsheets YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console'
./pipe 'gsheets YOUR_SHEET_ID KEYFILE keys/sheets.json | console'
./pipe '< examples/orders.csv | csv | gsheets write YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console'
./pipe '< examples/orders.csv | csv | gsheets write YOUR_SHEET_ID APPEND TOKEN ENV GOOGLE_SHEETS_TOKEN | console'
./pipe '< examples/orders.csv | csv | gsheets write YOUR_SHEET_ID REPLACE KEYFILE keys/sheets.json | console'
./pipe 'llm ollama:llama3.2 /List five fictional customers with city and total/ json | console'
./pipe '< examples/reviews.csv | csv | llm azure:my-deployment /Rate the sentiment of this review: {$review_text}/ into $sentiment | console'
./pipe '< examples/reviews.csv | csv | llm openrouter:anthropic/claude-sonnet-4 /Rate the sentiment of this review: {$review_text}/ into $sentiment | console'
./pipe 'llm openai:gpt-4o-mini /Say hello in one line/ key env OPENAI_API_KEY | console'
./pipe '< examples/library.json | spec $books.0.title 1 | console'
./pipe '< examples/library.json | json split $books | spec $title 1 | console'
./pipe '< examples/libs.jsonl | pick $branch == /Harbor/ | json split $books | json collect $books | console'
./pipe '< examples/catalog.json | json array | spec $customer 1 / / next $city next | console'
./pipe '< examples/objects.json | json objects | spec $title 1 | console'
./pipe '< examples/objects.json | json objects | take 10 | spec $title 1 | console'
```

A dollar sign followed by a field name, such as `$qty`, is the value of that field. `$books.0.title` is a 0-based array index. On Linux and macOS the JSON examples use single quotes so `$qty` reaches pipe. The Google Sheets lines use the same `YOUR_SHEET_ID` placeholder as the Windows block; share the sheet as Anyone with the link can view for a public read, or pass `TOKEN ENV` or `KEYFILE` for a private sheet and for every write. The `llm` lines need a model, the same way as the Windows block.

A `.py` program named in the pipeline reads records and writes records, the same way a `.rexx` program does. Python stages need Python 3.10 or later on the machine. The tour skips those demos if Python is not found.

The JUXTAPOSE example shows how to add the owning USER to each MDISK line. STRFIND sends the USER lines down the main path and the MDISK lines out its second output. SPEC adds a trailing blank to each USER line. JUXTAPOSE holds each USER line and puts it in front of each MDISK line arriving on its second input, producing records like `USER AAA MDISK 191`.

## What is in this folder

- `run-examples.ps1` / `run-examples.sh`: guided tour of about a dozen pipelines
- `phase1.ps1`: TAKE, DROP, NLOCATE, and STRIP
- `multistream.ps1`: labels and secondary streams
- `emit.rexx` / `emit.py`: write each argument as one record
- `upper.rexx` / `upper.py`: uppercase each record
- `prefix.rexx`, `filter.rexx`, `fields.rexx`, `chop.rexx`, `take.rexx`, `wrap.rexx`, `tee_say.rexx`, `callpipe_demo.rexx`, `callpipe_stream.rexx`, `callpipe_stem.rexx`, `callpipe_files.rexx`, `named_streams.rexx`, `addpipe_demo.rexx`, `luhn.rexx`: small REXX samples (`luhn.rexx` is an original Luhn mod-10 check that uses PEEKTO then CALLPIPE `*:`; `callpipe_stream.rexx` CALLPIPEs `*: | xlate | *:` so a large upstream plus TAKE can stop early; `callpipe_stem.rexx` CALLPIPEs a stem through XLATE; `callpipe_files.rexx` loops over file names with nested `callpipe < file | ... | *:`; `named_streams.rexx` SELECTs PRIMARY and SECONDARY by name; `addpipe_demo.rexx` ADDPIPEs `*: | literal hello` then READTO and a later OUTPUT)
- `gen-callpipe-files.ps1` / `.cmd` / `.sh`: write a temp file set for the one-line SPEC plus PIPCMD demo; `run-callpipe-files.ps1` / `.sh` is an optional longer runner
- `photo_workflow.rexx`: load photo names into a stem, LOOKUP leftovers, print commands (needs Regina)
- `varpool_demo.rexx`: STEM, VAR, VARSET, VARFETCH, REXXVARS, VARLOAD, VARDROP (needs Regina)
- `wordfreq.py`: count common words
- `webget.py`: fetch a URL (needs a network)
- `printtest.py`: `print()` goes to the terminal; only `output()` writes records
- `reverse_records.txt`: INSTORE REVERSE plus OUTSTORE (one copy-and-paste `pipe` command)
- `json_rows.txt`: JSON and CSV (`$qty` field refs, array index, SPLIT, ARRAY, OBJECTS)
- `orders.csv`: sample rows for the CSV example (`customer`, `amount`, `region`, `qty`)
- `orders.parquet`: the same three sales rows as a Parquet file, for the `PARQUET` reader example. `parquet write` can rebuild a file like this from `orders.csv`. Spark writes a folder instead of one file; `tests/fixtures/orders-spark` is that CSV after `partitionBy("region")`, and `parquet` reads the folder directly.
- `orders.arrow`: the same three sales rows as an Arrow IPC file, for the `ARROW` reader example. `arrow write` can rebuild a file like this from `orders.csv`.
- `orders.db`: the same three sales rows as a SQLite database with an `orders` table, for the `SQLITE` reader example. `sqlite write` can rebuild a file like this from `orders.csv`.
- `orders.xlsx`: the same three sales rows as an Excel workbook, for the `EXCEL` reader example. `excel write` can rebuild a file like this from `orders.csv`.
- `cities.csv`: city, latitude, and longitude for the `HTTP` example
- `tickets.jsonl`: two help-desk tickets for the `HTTP` POST example
- `reviews.csv`: two marina reviews (`review_text`, `stars`) for the `LLM` example
- `page.html`: a tiny HTML snippet for `UNTAG` and `HTMLDECODE`
- `cells.html`: two table cells on one line, for `UNTAG BLANK`
- `tables.html`: two small tables, for `HTMLTABLE`
- `table-cells.html`: footnotes, `<br>`, colspan, entities, and a nested table
- `table-span.html`: a cell split across two records, for `HTMLTABLE`
- `to-encode.txt`: plain text with `&` and `<`, for `HTMLENCODE`
- `nbsp.txt`: `Oslo&nbsp;Norway`, for `HTMLDECODE BLANK`
- `library.json`: one library branch object with a `books` array
- `libs.jsonl`: three library branches, each with a nested `books` array
- `aisles.json`: library aisles keyed `"0"` and `"1"` (object keys, not an array)
- `catalog.json`: pretty-printed JSON array of objects (for `json array`)
- `objects.json`: consecutive JSON objects, not wrapped in an array (for `json objects`)
- `quoted.csv`: a comma and a quote inside CSV fields
- `contacts.csv`: city and zip, with a leading zero in the zip
- `notes.txt`: two plain text lines (not JSON)
- `scores.json`: a JSON array of numbers
- `broken.json`: invalid JSON
- `guest.json`: a JSON object whose `note` is null
- `inbox.json`: an Inbox object whose `messages` array is empty
- `lines.txt`: sample input
- `users.txt`: sample USER and MDISK lines for the JUXTAPOSE example
- `update-*.txt`: sample files for the UPDATE stage
- `showcase/`: ASA print report to JSON Lines
- `marina/`: Cedar Cove harbor, four CSV tables to nested documents and back
- `sales-rollup/`: Harbor Street bakery, an Excel workbook of daily sales into SQLite and Arrow, and the matching Google Sheets write
- `wikipedia-population/`: fetch Wikipedia’s states-by-population table with `HTTP`, then `HTMLTABLE` to reshape the first table

## Live CALLPIPE from a Regina stage

A `.rexx` stage can CALLPIPE `*: | xlate 1-* upper | *:` and records still flow one at a time. Pair that with a large producer and TAKE so the pipeline stops after ten lines instead of draining the rest of the input.

Windows, from the folder that contains `pipe.exe`:

```text
pipe.exe "literal hello world| duplicate 10000 | examples\callpipe_stream.rexx | take 10 | console"
```

PowerShell:

```text
.\pipe.exe "literal hello world| duplicate 10000 | examples\callpipe_stream.rexx | take 10 | console"
```

Linux and macOS, from the folder that contains `pipe`:

```text
./pipe "literal hello world| duplicate 10000 | examples/callpipe_stream.rexx | take 10 | console"
```

Expected output is ten lines of `HELLO WORLD`.

A helper stage can also stream a stem. STEM runs in the parent; reverse SHV reads the helper's Regina pool.

Windows, from the folder that contains `pipe.exe`:

```text
.\pipe.exe "examples\callpipe_stem.rexx | console"
```

Expected output is three lines: `ONE`, `TWO`, `THREE`.

## Live ADDPIPE from a REXX stage

ADDPIPE adds a nested pipeline to the running set and returns at once. The demo inserts `literal hello` on the stage's input, so READTO sees hello, and a later OUTPUT still runs. One upstream record (`ignored`) is not read. Two output records. No ELASTIC.

Windows, from the folder that contains `pipe.exe`:

```text
.\pipe.exe "literal ignored| examples\addpipe_demo.rexx | console"
```

Linux and macOS, from the folder that contains `pipe`:

```text
./pipe "literal ignored| examples/addpipe_demo.rexx | console"
```

Expected output:

```text
hello
still-here
```

## Streaming CALLPIPE with many files

Make a folder of small text files, then run one `pipe` command. The generator writes the files and a list of their paths (GETFILES reads file contents, it does not glob a directory). The pipeline reads that list, and SPEC builds one command per path: `callpipe < thatfile | xlate 1-* upper | *:`. Write a bar inside the SPEC text as two bars (`||`) so it is not a pipeline separator. PIPCMD runs each nested CALLPIPE as records arrive, so the first uppercase lines print before the last file is opened. Add `pipcmd stop anyeof | take 10` at the end to keep ten lines and leave the rest unread. Expected output is `FILE=0001 LINE=0001` and so on, all uppercase: 200 lines for the 50-file set, or exactly ten lines with `take 10`.

Generate the files once (from the folder that contains `pipe.exe` / `pipe`):

```text
examples\gen-callpipe-files.cmd -Files 50 -Lines 4 -Width 48
```

```text
powershell -ExecutionPolicy Bypass -File .\examples\gen-callpipe-files.ps1 -Files 50 -Lines 4 -Width 48
```

```text
sh ./examples/gen-callpipe-files.sh --files 50 --lines 4 --width 48
```

Then this is the whole demo. Command Prompt:

```text
pipe.exe "< %TEMP%\pipe-callpipe-files\paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd | console"
```

PowerShell 5.1 (the `$env:TEMP` bit is the only PowerShell in this line):

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd | console"
```

Linux and macOS:

```text
./pipe "< /tmp/pipe-callpipe-files/paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd | console"
```

Same pipeline, stop after ten lines. Command Prompt:

```text
pipe.exe "< %TEMP%\pipe-callpipe-files\paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd stop anyeof | take 10 | console"
```

PowerShell 5.1:

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd stop anyeof | take 10 | console"
```

Linux and macOS:

```text
./pipe "< /tmp/pipe-callpipe-files/paths.txt | spec /callpipe < / 1 1-* next / || xlate 1-* upper || *:/ next | pipcmd stop anyeof | take 10 | console"
```

`take 10` should print:

```text
FILE=0001 LINE=0001 XXXX...
FILE=0001 LINE=0002 XXXX...
FILE=0001 LINE=0003 XXXX...
FILE=0001 LINE=0004 XXXX...
FILE=0002 LINE=0001 XXXX...
FILE=0002 LINE=0002 XXXX...
FILE=0002 LINE=0003 XXXX...
FILE=0002 LINE=0004 XXXX...
FILE=0003 LINE=0001 XXXX...
FILE=0003 LINE=0002 XXXX...
```

and then exit. That is streaming. If it paused until every file was read, that would be buffering.

The rest of this section is extra: which REXX engine actually runs, how to watch memory, the REXX stage, and a longer `run-callpipe-files` script if you want the three demos in one go.

### Which REXX interpreter actually runs a `.rexx` stage

There is no supported switch to force the embedded subset interpreter (`PIPE_FORCE_SUBSET` is not a thing). Discovery is: use Regina when a library is found, otherwise the subset.

| How you run `pipe` | Engine for a top-level `.rexx` stage | Does this demo's CALLPIPE stream? |
|---|---|---|
| Windows zip (`regina.dll` next to `pipe.exe`) | Regina helper | READTO, STREAMSTATE, and nested CALLPIPE are live, so TAKE can stop the path list and each file streams. |
| Linux or macOS with `libregina` installed and discoverable | Regina helper | Same as the Windows zip. `PIPE_REGINA_INPROC=1` restores drain, run, flush. |
| Linux or macOS with no Regina | Subset interpreter | Yes. `READTO` / `PEEKTO` / `CALLPIPE` / `OUTPUT` talk to a live `StageCtx`. |
| Nested `.rexx` under an already running Regina `RexxStart` | Subset (Regina 3.9 cannot re-enter) | Yes, but that is not a supported way to opt out of Regina for this demo. |

PIPCMD is the cleaner streaming path on every host, including the Windows zip. It issues `CALLPIPE` on a live `StageCtx`, so records move one at a time even when Regina is sitting next to `pipe.exe` unused.

Streaming looks like this: `FILE=0001` lines print while later files are still unread, RSS stays near a few records, and `take 10` returns after ten lines. Buffering looks like this: nothing prints until every file has been read, RSS climbs toward the size of the file set, and `take 10` still reads everything first (then prints ten lines).

`--trace` on a live caller shows `CALLPIPE enter` / `WRITE` / `CALLPIPE exit` interleaved with later files. A Regina stage traces a drain, then a burst of writes at the end.

### Extra: generator flags, memory, REXX, and a longer script

Parameters are number of files, lines per file, and line width. The script prints `OUTDIR=`, `PATHS=`, and `COMMANDS=`. Default output is `%TEMP%\pipe-callpipe-files` on Windows and `/tmp/pipe-callpipe-files` on Unix. To try a directory of your own, pass `-OutDir` / `--outdir` (keep it outside git, or under the gitignored `examples/callpipe-data/`). Each record looks like `file=0001 line=0001` plus `x` padding.

If you want the three demos (small files, large files, take 10) without pasting the SPEC line, `run-callpipe-files.ps1` / `run-callpipe-files.sh` still do that. Add `-Way rexx` / `--way rexx` for the REXX stage, or `-Demo take` / `--demo take` for early-stop only.

### (a) Many small files

Same 50-file set, using the generator's `commands.txt` (SPEC already applied). Windows:

```text
.\pipe.exe "< %TEMP%\pipe-callpipe-files\commands.txt | pipcmd | console"
```

In Command Prompt, `%TEMP%` expands. In PowerShell use `$env:TEMP` in double quotes:

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\commands.txt | pipcmd | console"
```

Linux and macOS:

```text
./pipe "< /tmp/pipe-callpipe-files/commands.txt | pipcmd | console"
```

Expected: 200 records, `FILE=0001 LINE=0001` first, `FILE=0050 LINE=0004` last. First output is the first line of the first file, not a pause until file 50.

The REXX stage (path list and nested CALLPIPE are live on the subset interpreter and on the Regina helper):

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\paths.txt | examples\callpipe_files.rexx | console"
./pipe "< /tmp/pipe-callpipe-files/paths.txt | examples/callpipe_files.rexx | console"
```

### (b) A few large files, watch memory

Generate something big enough to see in a memory display, small enough to keep on disk:

```text
examples\gen-callpipe-files.cmd -Files 3 -Lines 20000 -Width 120
sh ./examples/gen-callpipe-files.sh --files 3 --lines 20000 --width 120
```

`BYTES_HINT` is about 7 MB. Then the same PIPCMD pipeline as (a).

Windows: Task Manager, Details, `pipe.exe`, Memory (Private Working Set). It should stay far under the file-set size while records print.

Linux: GNU `time` if you have it (`sudo apt-get install time` on Debian/Ubuntu), then:

```text
/usr/bin/time -v ./pipe "< /tmp/pipe-callpipe-files/commands.txt | pipcmd | console"
```

Look at Maximum resident set size. Without GNU time, start the pipeline and in another terminal sample RSS (`ps -o rss= -p PID`, or `grep VmRSS /proc/PID/status`). macOS: Activity Monitor, or `time -l` on the `pipe` command (the `maximum resident set size` line).

Streaming: RSS stays near the process baseline plus a few records. Buffering: RSS climbs by megabytes toward `BYTES_HINT` (and a second copy on the way out) before the first line prints.

### (c) `take 10` stops early

PIPCMD, same 50-file set as (a). `stop anyeof` makes PIPCMD halt when TAKE closes the output, so later command records (and later files) are never issued:

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\commands.txt | pipcmd stop anyeof | take 10 | console"
./pipe "< /tmp/pipe-callpipe-files/commands.txt | pipcmd stop anyeof | take 10 | console"
```

Expected: exactly ten records (file 1's four lines, file 2's four lines, then the first two lines of file 3):

```text
FILE=0001 LINE=0001 XXXX...
FILE=0001 LINE=0002 XXXX...
FILE=0001 LINE=0003 XXXX...
FILE=0001 LINE=0004 XXXX...
FILE=0002 LINE=0001 XXXX...
FILE=0002 LINE=0002 XXXX...
FILE=0002 LINE=0003 XXXX...
FILE=0002 LINE=0004 XXXX...
FILE=0003 LINE=0001 XXXX...
FILE=0003 LINE=0002 XXXX...
```

and then the pipeline ends. That is streaming: TAKE 10 closed the stream after ten lines, and files 4 through 50 were not opened.

REXX plus TAKE (subset and Regina helper stop the path list via STREAMSTATE; `PIPE_REGINA_INPROC=1` still reads every path first):

```text
.\pipe.exe "< $env:TEMP\pipe-callpipe-files\paths.txt | examples\callpipe_files.rexx | take 10 | console"
./pipe "< /tmp/pipe-callpipe-files/paths.txt | examples/callpipe_files.rexx | take 10 | console"
```

You can make the contrast loud by generating the large set from (b) and appending `| take 10`. PIPCMD and a Regina helper both return after ten lines. `PIPE_REGINA_INPROC=1` still reads all three large files before those ten lines appear.

## More

The long developer catalog (every harvested `pipe` line and expected output) lives at `docs/examples-reference.md` in a release zip or tarball, and in the git repo.

https://github.com/portable-pipelines/portable-pipelines
