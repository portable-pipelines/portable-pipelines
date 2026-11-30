# HTML tags and character references

Web pages arrive as HTML: tags such as `<td>` around the text you want, and
character references such as `&amp;` and `&#160;` standing in for characters.
`UNTAG`, `HTMLDECODE`, and `HTMLENCODE` are the stages that work with that
markup. A common pipe is `http get` to fetch a page, `untag` to keep the
text, and `htmldecode` to turn the references into characters.

Sample files live next to the binary in a clone:

- [`examples/page.html`](../examples/page.html): a tiny table, a comment, a
  script, a quoted attribute, and a couple of character references
- [`examples/cells.html`](../examples/cells.html): two table cells on one line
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

`HTTP GET` with `LINES` writes each line of the page as a record. `UNTAG`
removes the markup. `HTMLDECODE` turns the character references into
characters. `LOCATE` keeps the records that mention United States, and `TAKE`
keeps the first three of those:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_countries_and_dependencies_by_population lines | untag | htmldecode | locate /United States/ | take 3 | console"
```

The live page changes, so the records you get match the page as it is now.
This command talks to the network; the other examples on this page read files
in `examples`.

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
