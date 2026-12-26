# Harbor Street bakery

The office at Harbor Street writes each day's sales into a workbook. Each
row is one line: the day, the shop, the pastry, the aisle, how many went
out, and the unit price. This folder reads that workbook, keeps the lines
over twenty-five dollars, stores those rows in SQLite and Arrow, and shows
the matching write to Google Sheets.

Run these from the folder that contains `pipe` (the repository root, if you
built from source). Each Windows command is one double-quoted line for
Command Prompt. On Linux and macOS, put the pipeline in single quotes so
`$qty` reaches `pipe` as those characters.

Create the output folder before the write commands if you are not using a
script (`mkdir examples\sales-rollup\out` or `mkdir examples/sales-rollup/out`).
That folder is generated, and it is not in git.

## The files

- `sales.csv` — eight bakery lines, the same rows as the workbook. You can
  read this in a text editor.
- `sales.xlsx` — those same rows as an Excel workbook. `excel write` can
  rebuild a file like this from `sales.csv`.

## Look at the workbook

Windows, from the folder that contains `pipe.exe`:

```text
pipe "excel examples\sales-rollup\sales.xlsx | console"
```

Linux and macOS:

```text
./pipe 'excel examples/sales-rollup/sales.xlsx | console'
```

```text
{"sold_on":"2026-12-20","shop":"Harbor Street","pastry":"Almond croissant","aisle":"Case","qty":4,"unit_price":5}
{"sold_on":"2026-12-20","shop":"Harbor Street","pastry":"Rye loaf","aisle":"Shelf","qty":2,"unit_price":7}
{"sold_on":"2026-12-20","shop":"Quay Side","pastry":"Almond croissant","aisle":"Case","qty":12,"unit_price":5}
{"sold_on":"2026-12-20","shop":"Quay Side","pastry":"Lemon tart","aisle":"Case","qty":3,"unit_price":6}
{"sold_on":"2026-12-21","shop":"Harbor Street","pastry":"Rye loaf","aisle":"Shelf","qty":1,"unit_price":7}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Pecan bun","aisle":"Case","qty":8,"unit_price":4}
{"sold_on":"2026-12-21","shop":"Harbor Street","pastry":"Lemon tart","aisle":"Case","qty":6,"unit_price":6}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Rye loaf","aisle":"Shelf","qty":4,"unit_price":7}
```

Each data row became one JSON object. `$qty` and `$unit_price` are numbers.

## Keep the large lines

`json add` writes quantity times unit price onto `$line_total`. `pick`
keeps the rows whose total is greater than 25. `spec` prints the shop, the
pastry, and that total.

Windows:

```text
pipe "excel examples\sales-rollup\sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | spec $shop 1 / / next $pastry next / / next $line_total next | console"
```

Linux and macOS:

```text
./pipe 'excel examples/sales-rollup/sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | spec $shop 1 / / next $pastry next / / next $line_total next | console'
```

```text
Quay Side Almond croissant 60
Quay Side Pecan bun 32
Harbor Street Lemon tart 36
Quay Side Rye loaf 28
```

The almond croissants at Harbor Street are 20, so that row is gone.

## Write the cleaned rows to SQLite

`sqlite write` creates the database file and the table when they are
missing. `REPLACE` drops and recreates the table, so running the command
again is safe. When the output is connected, each record is copied
through, the same way `>` copies through.

Windows:

```text
pipe "excel examples\sales-rollup\sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | sqlite write examples\sales-rollup\out\sales.db lines REPLACE | console"
```

Linux and macOS:

```text
./pipe 'excel examples/sales-rollup/sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | sqlite write examples/sales-rollup/out/sales.db lines REPLACE | console'
```

```text
{"sold_on":"2026-12-20","shop":"Quay Side","pastry":"Almond croissant","aisle":"Case","qty":12,"unit_price":5,"line_total":60}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Pecan bun","aisle":"Case","qty":8,"unit_price":4,"line_total":32}
{"sold_on":"2026-12-21","shop":"Harbor Street","pastry":"Lemon tart","aisle":"Case","qty":6,"unit_price":6,"line_total":36}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Rye loaf","aisle":"Shelf","qty":4,"unit_price":7,"line_total":28}
```

## Write the same rows to Arrow

Windows:

```text
pipe "excel examples\sales-rollup\sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | arrow write examples\sales-rollup\out\sales.arrow | console"
```

Linux and macOS:

```text
./pipe 'excel examples/sales-rollup/sales.xlsx | json add $line_total = $qty * $unit_price | pick $line_total > /25/ | arrow write examples/sales-rollup/out/sales.arrow | console'
```

```text
{"sold_on":"2026-12-20","shop":"Quay Side","pastry":"Almond croissant","aisle":"Case","qty":12,"unit_price":5,"line_total":60}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Pecan bun","aisle":"Case","qty":8,"unit_price":4,"line_total":32}
{"sold_on":"2026-12-21","shop":"Harbor Street","pastry":"Lemon tart","aisle":"Case","qty":6,"unit_price":6,"line_total":36}
{"sold_on":"2026-12-21","shop":"Quay Side","pastry":"Rye loaf","aisle":"Shelf","qty":4,"unit_price":7,"line_total":28}
```

## Query the SQLite table

A delimited string is SQL. This groups the cleaned lines by shop.

Windows:

```text
pipe "sqlite examples\sales-rollup\out\sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | spec $shop 1 / / next $total next | console"
```

Linux and macOS:

```text
./pipe 'sqlite examples/sales-rollup/out/sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | spec $shop 1 / / next $total next | console'
```

```text
Harbor Street 36
Quay Side 120
```

Quay Side kept three lines (60, 32, and 28). Harbor Street kept one (36).

Read every cleaned row back from the table with a bare table name.

Windows:

```text
pipe "sqlite examples\sales-rollup\out\sales.db lines | spec $shop 1 / / next $pastry next / / next $line_total next | console"
```

Linux and macOS:

```text
./pipe 'sqlite examples/sales-rollup/out/sales.db lines | spec $shop 1 / / next $pastry next / / next $line_total next | console'
```

```text
Quay Side Almond croissant 60
Quay Side Pecan bun 32
Harbor Street Lemon tart 36
Quay Side Rye loaf 28
```

## Read the Arrow file

Windows:

```text
pipe "arrow examples\sales-rollup\out\sales.arrow | spec $shop 1 / / next $pastry next / / next $line_total next | console"
```

Linux and macOS:

```text
./pipe 'arrow examples/sales-rollup/out/sales.arrow | spec $shop 1 / / next $pastry next / / next $line_total next | console'
```

```text
Quay Side Almond croissant 60
Quay Side Pecan bun 32
Harbor Street Lemon tart 36
Quay Side Rye loaf 28
```

## Publish the summary to Google Sheets

This command needs `TOKEN ENV` or `KEYFILE` credentials. It is not a
public read. `REPLACE` is the default write. Replace `YOUR_SHEET_ID` with
the ID from your spreadsheet URL. Share the spreadsheet with the service
account email if you use `KEYFILE`.

Windows:

```text
pipe "sqlite examples\sales-rollup\out\sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
```

```text
pipe "sqlite examples\sales-rollup\out\sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID REPLACE KEYFILE C:\keys\sheets.json | console"
```

```text
pipe "sqlite examples\sales-rollup\out\sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID APPEND TOKEN ENV GOOGLE_SHEETS_TOKEN | console"
```

Linux and macOS:

```text
./pipe 'sqlite examples/sales-rollup/out/sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID TOKEN ENV GOOGLE_SHEETS_TOKEN | console'
```

```text
./pipe 'sqlite examples/sales-rollup/out/sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID REPLACE KEYFILE keys/sheets.json | console'
```

```text
./pipe 'sqlite examples/sales-rollup/out/sales.db #SELECT shop, SUM(line_total) AS total FROM lines GROUP BY shop ORDER BY shop# | gsheets write YOUR_SHEET_ID APPEND TOKEN ENV GOOGLE_SHEETS_TOKEN | console'
```

When credentials are present, the write copies each record through, so
the console prints the same two summary rows:

```text
{"shop":"Harbor Street","total":36}
{"shop":"Quay Side","total":120}
```

`APPEND` adds rows after data that is already in the sheet. Use `REPLACE`
when you want a matching header row and a fresh range.

A public Google Sheet (Anyone with the link can view) can be read with no
token. That setting is in the ordinary Share menu. Copy-and-paste lines
for a public read, and for authenticated `APPEND` / `REPLACE`, live in
[examples/README.md](../README.md).
