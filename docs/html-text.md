# HTML tags, character references, and tables

Web pages arrive as HTML: tags such as `<td>` around the text you want, and
character references such as `&amp;` and `&#160;` standing in for characters.
`UNTAG`, `HTMLDECODE`, and `HTMLENCODE` work with that markup on each record.
`HTMLTABLE` reads a page and writes one record per table row. A common pipe
is `http get` to fetch a page and `htmltable` to take the first table.

Sample files live next to the binary in a clone:

- [`examples/page.html`](../examples/page.html): a tiny table, a comment, a
  script, a quoted attribute, and a couple of character references
- [`examples/cells.html`](../examples/cells.html): two table cells on one line
- [`examples/tables.html`](../examples/tables.html): two small tables, for
  `HTMLTABLE`
- [`examples/table-cells.html`](../examples/table-cells.html): footnotes,
  `<br>`, a colspan cell, entities, and a nested table
- [`examples/table-span.html`](../examples/table-span.html): a cell split
  across two records
- [`examples/to-encode.txt`](../examples/to-encode.txt): plain text with `&`
  and `<` in it
- [`examples/nbsp.txt`](../examples/nbsp.txt): a non-breaking space written as
  `&nbsp;`

## Running these examples in Command Prompt

Open Command Prompt and change directory to the folder that holds `pipe.exe`
(the repository root, if you built from source). Each example is one command.
The whole pipeline sits inside double quotes:

```text
pipe "< examples\page.html | untag | console"
```

If Command Prompt does not find `pipe`, write `pipe.exe` instead. Paths use a
backslash. On Linux and macOS, swap those double quotes for single quotes, and
you can use a slash in paths.

## UNTAG

`UNTAG` reads each record, removes HTML and XML tags, and writes the text that
remains. Comments from `<!--` to `-->` are removed. The content of `<script>`
and `<style>` elements is dropped. Tags, comments, and those two elements can
start on one record and finish on a later one; the stage keeps that state as
records flow.

### Syntax diagram

```text
UNTAG [BLANK]
```

### What the operands do

With no operand, each tag is removed and the text on either side of it sits
together. `BLANK` writes one space for each tag and each comment, so adjacent
cells stay apart.

A tag begins at `<` followed by a letter, `/`, `!`, or `?`. A `>` inside a
quoted attribute does not end the tag. A `<` that is not the start of a tag
stays in the text.

### Take the text out of a small page

`examples\page.html` is four lines:

```text
<tr><td>Oslo</td><td>Norway</td></tr>
<tr><td>Leeds</td><td>United Kingdom</td></tr>
<p>Fish &amp; chips <!-- secret -->&ndash; a staple.</p>
<script>alert(1)</script><div title="a>b">quoted greater-than</div>
```

```text
pipe "< examples\page.html | untag | console"
```

```text
OsloNorway
LeedsUnited Kingdom
Fish &amp; chips &ndash; a staple.
quoted greater-than
```

The comment and the script are gone. The `>` in the quoted `title` stayed
inside the tag, so `quoted greater-than` is the text of that line. Character
references are still in the text; `HTMLDECODE` is the next stage for those.

### Keep table cells apart

`examples\cells.html` is one line, two cells:

```text
<td>Oslo</td><td>Norway</td>
```

Without `BLANK` the two words run together:

```text
pipe "< examples\cells.html | untag | console"
```

```text
OsloNorway
```

With `BLANK` each tag becomes a space. `SPACE` then collapses those spaces to
one blank between the words:

```text
pipe "< examples\cells.html | untag blank | space | console"
```

```text
Oslo Norway
```

### Fetch a Wikipedia table

`HTTP GET` with `LINES` writes each line of the page as a record.
`HTMLTABLE` turns the first table into rows. The U.S. states-by-population
walkthrough prints the ten largest states:

[examples/wikipedia-population/README.md](../examples/wikipedia-population/README.md)

The walkthrough fetches a live page. The other examples on this page
read files in `examples`.

## HTMLDECODE

`HTMLDECODE` converts character references to characters on each record.

Named references use the HTML5 list and end with a semicolon: `&amp;`,
`&lt;`, `&gt;`, `&quot;`, `&apos;`, `&nbsp;`, `&ndash;`, `&mdash;`, `&rsquo;`,
`&copy;`, and the rest of that list. Decimal references look like `&#160;`.
Hexadecimal references look like `&#xA0;` or `&#XA0;`. A name or number that
is not on the list, or a reference that is missing its semicolon, is left as
it was.

`&nbsp;`, `&#160;`, and `&#xA0;` become a non-breaking space (U+00A0). `BLANK`
writes a space (U+0020) for those instead.

UTF-8 text is copied as it is. Bytes that are not UTF-8 are copied as they
are.

### Syntax diagram

```text
HTMLDECODE [BLANK]
```

### Decode the page after UNTAG

```text
pipe "< examples\page.html | untag | htmldecode | console"
```

```text
OsloNorway
LeedsUnited Kingdom
Fish & chips – a staple.
quoted greater-than
```

`&amp;` is now `&`, and `&ndash;` is now an en dash.

### Write a space for a non-breaking space

`examples\nbsp.txt` is one line:

```text
Oslo&nbsp;Norway
```

```text
pipe "< examples\nbsp.txt | htmldecode blank | console"
```

```text
Oslo Norway
```

## HTMLENCODE

`HTMLENCODE` is the reverse for the five characters that must be escaped so
the text can sit in HTML. It writes:

- `&` as `&amp;`
- `<` as `&lt;`
- `>` as `&gt;`
- `"` as `&quot;`
- `'` as `&apos;`

Every other byte, including UTF-8 text, is copied as it is.

### Syntax diagram

```text
HTMLENCODE
```

### Escape a short snippet

`examples\to-encode.txt` is one line:

```text
Fish & chips <tag>
```

```text
pipe "< examples\to-encode.txt | htmlencode | console"
```

```text
Fish &amp; chips &lt;tag&gt;
```

`HTMLDECODE` after `HTMLENCODE` restores that original line:

```text
pipe "< examples\to-encode.txt | htmlencode | htmldecode | console"
```

```text
Fish & chips <tag>
```

## HTMLTABLE

`HTMLTABLE` reads HTML records and writes one record per table row. A table
can start on one record and finish on a later one; the stage reads every
input record, then writes the rows. Tags come off. Character references
become characters, and a non-breaking space becomes a space. Blanks inside
a cell are trimmed and collapsed to a single space.

The default is the first `<table>` in the input. Cells are separated by a
tab. `SPEC FIELDSEPARATOR TAB` reads that tab as the field break.

### Syntax diagram

```text
HTMLTABLE [number | ALL] [CONTAINING delimitedString] [SEPARATOR xorc | TAB] [CSV] [NOHEADER] [REFERENCES]
```

### What the operands do

With no operand, the first table is written. A number selects that table,
counting from 1 in the order the `<table>` tags appear, including nested
tables. `ALL` writes every selected table and puts one empty record between
tables.

`CONTAINING` takes a delimited string. The stage keeps tables whose caption
and cell text contain that string. The match is case-sensitive. A number
with `CONTAINING` is the nth matching table. `ALL CONTAINING` writes every
matching table.

`SEPARATOR` takes an xorc: one character, two hex digits, `BLANK`, `SPACE`,
or `TABULATE`. `SEP` is a short form of `SEPARATOR`. `TAB` writes a tab,
which is also the default. `CSV` writes comma-separated rows with quoting,
so a field that holds a comma or a quote stays one field, and the output
feeds the `CSV` stage. `SEPARATOR`, `TAB`, and `CSV` cannot be combined.

Header rows stay in the output. A header row is a row inside `<thead>`, or
a row whose cells are all `<th>`. `NOHEADER` drops those rows. A data row
may still start with a `<th>` (a row heading) next to `<td>` cells; that
row is kept.

`<td>` and `<th>` are both cells. Nested tags such as `<a>` and `<span>`
leave their text. `<br>` in a cell becomes a space. The content of
`<script>` and `<style>` is dropped. A `<sup>` whose class is `reference`
(a footnote marker) is dropped; `REFERENCES` keeps that text.

A `colspan` cell occupies that many columns. The text sits in the first of
those columns, and the rest are empty, so later cells keep their places. A
`rowspan` cell occupies that many rows. The text sits in the first row, and
later rows in the span get an empty cell in that column. A nested `<table>`
is a table of its own. Its rows are not mixed into the parent row, and the
parent cell does not include the nested table’s text.

If the selected table is not in the input, the stage writes nothing.

### Take the first table

`examples\tables.html` is two small tables. The first has a caption, a
header row, and two cities:

```text
pipe "< examples\tables.html | htmltable | console"
```

```text
City	Country
Oslo	Norway
Stockholm	Sweden
```

The cells are separated by a tab. `SPEC FIELDSEPARATOR TAB` reads each
cell as a field. This command puts an `@` between the city and the
country so the break is easy to see:

```text
pipe "< examples\tables.html | htmltable | spec fieldseparator tab field 1 1 /@/ next field 2 next | console"
```

```text
City@Country
Oslo@Norway
Stockholm@Sweden
```

### Pick a table by number or by text

`SEPARATOR @` writes `@` between cells. Table 2 is the Other cities table:

```text
pipe "< examples\tables.html | htmltable 2 separator @ | console"
```

```text
Leeds@United Kingdom
Fish & chips@a staple
```

`CONTAINING /Other/` finds the same table from its caption:

```text
pipe "< examples\tables.html | htmltable containing /Other/ separator @ | console"
```

```text
Leeds@United Kingdom
Fish & chips@a staple
```

`ALL` writes both tables, with one empty record between them:

```text
pipe "< examples\tables.html | htmltable all separator @ | console"
```

```text
City@Country
Oslo@Norway
Stockholm@Sweden

Leeds@United Kingdom
Fish & chips@a staple
```

### Drop the header row

`NOHEADER` drops the `<thead>` row. The two city rows remain:

```text
pipe "< examples\tables.html | htmltable noheader separator @ | console"
```

```text
Oslo@Norway
Stockholm@Sweden
```

### Write CSV for the CSV stage

`CSV` quotes a comma or a quote inside a cell. The first row is the header,
so `CSV` after `HTMLTABLE CSV` turns each later row into a JSON object.
The header cells are `City` and `Country`, and those names are the fields:

```text
pipe "< examples\tables.html | htmltable csv | csv | spec $City 1 / in / next $Country next | console"
```

```text
Oslo in Norway
Stockholm in Sweden
```

### Footnotes, breaks, entities, colspan, and a nested table

`examples\table-cells.html` is one table with a footnote marker, a
character reference, a `<br>`, a `colspan`, and a nested table.

```text
pipe "< examples\table-cells.html | htmltable separator @ | console"
```

```text
Oslo@Fish & chips@Oslo Norway
line break@wide@
outer@side@
```

The `[1]` footnote is gone. `&amp;` is `&`, and `&nbsp;` is a space.
`line<br>break` is `line break`. The wide cell occupies two columns, so
the third cell on that row is empty. The nested table is not mixed into
`outer`; it is table 2:

```text
pipe "< examples\table-cells.html | htmltable 2 | console"
```

```text
inner
```

`REFERENCES` keeps the footnote marker:

```text
pipe "< examples\table-cells.html | htmltable references separator @ | console"
```

```text
Oslo[1]@Fish & chips@Oslo Norway
line break@wide@
outer@side@
```

### Markup that spans records

`examples\table-span.html` splits a cell across two lines:

```text
pipe "< examples\table-span.html | htmltable | console"
```

```text
Os lo
```

The two pieces sit in one cell, and the line break collapses to a space.
