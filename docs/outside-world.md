# Talking to the outside world

Some stages send records out of the machine and bring replies back. `HTTP` is
the first of these. It makes a web request for a URL, or one request for each
input record, and writes the reply as records the rest of the pipeline can
read.

This page is the user reference for `HTTP`. How the worker thread and secrets
are built is in [design/outside-world-stages.md](design/outside-world-stages.md).

## Running these examples in Command Prompt

Open Command Prompt and change directory to the folder that holds `pipe.exe`
(the repository root, if you built from source). Each example is one command.
The whole pipeline sits inside double quotes:

```text
pipe "< examples\cities.csv | csv | console"
```

If Command Prompt does not find `pipe`, write `pipe.exe` instead. Paths use a
backslash. On Linux and macOS, swap those double quotes for single quotes, and
you can use a slash in paths.

Use `set VAR=value` to put a token in the environment before a command that
reads it with `ENV`.

## Syntax diagram

```text
HTTP [GET|POST|PUT|PATCH|DELETE|HEAD] [url]
     [BODY RECORD | BODY $field]
     [JSON] [INTO $field | ENVELOPE | LINES]
     [HEADER key value | HEADER key ENV variable]...
     [BEARER ENV variable]
     [OK codes] [TIMEOUT seconds] [RETRY n] [PARALLEL n] [LIMIT n]
     [WRITE]
```

## What the operands do

As the first stage, `HTTP` makes one request to the url. Later in a pipeline
it makes one request per input record.

The url is a word with no blanks. `{$field}` inside it is replaced by that
field, URL-encoded, and `{record}` by the whole record. With no url operand,
each input record is the URL.

Records in can be any record. For `POST`, `PUT`, and `PATCH` the record is the
request body unless `BODY $field` picks one field. `BODY RECORD` sends the
whole record as the body.

By default the response body is one record. `LINES` writes one record per line
of a text body. `JSON` parses the body and writes an object as one record.
`INTO $field` adds the response to the input object, so the original fields
stay. `ENVELOPE` writes an object with `url`, `status`, `headers`, `body`, and
`ms`.

The primary output gets responses with an OK status: 2xx, plus any codes listed
after `OK`. The secondary output gets one JSON record per failure, with
`input`, `url`, `status`, and `error`. When the secondary output is not
connected, the first failure fails the stage and names the stage position.

`DELETE` requires the `WRITE` keyword. Without it the stage is rejected and the
message tells you to add `WRITE`. `GET`, `HEAD`, `POST`, `PUT`, and `PATCH` do
not need it.

`HEADER key ENV variable` and `BEARER ENV variable` read the value from the
environment when the request is sent. A literal value for `Authorization`,
`Cookie`, or a key-like header is rejected, with a hint to use `ENV`. Secret
values never appear in messages, the trace, `ENVELOPE` headers, or the GUI
Records pane. `HTTPS_PROXY` and `NO_PROXY` are honoured.

`RETRY n` retries on connection errors, on 429 (and respects `Retry-After`),
and on 5xx, with backoff. `TIMEOUT seconds` is per request (the default is 30).
`PARALLEL n` runs up to n requests at once and still writes replies in input
order. `LIMIT n` caps the number of requests in one run. In the GUI, stepping
sends one request per step, and `PARALLEL` drops to 1 while stepping.

## Current temperature for each city in a CSV file

`examples\cities.csv` has a city, a latitude, and a longitude:

```text
city,lat,lon
Boston,42.36,-71.06
Denver,39.74,-104.99
```

The pipeline reads those rows, asks Open-Meteo for the current temperature at
each point, and prints the city next to that number:

```text
pipe "< examples\cities.csv | csv | http get https://api.open-meteo.com/v1/forecast?latitude={$lat}&longitude={$lon}&current=temperature_2m json into $weather | spec $city 1 $weather.current.temperature_2m nextword | console"
```

```text
Boston 3.1
Denver -2.4
```

The temperatures in that block are a sample of the shape of the output. The
live API returns the weather at the moment you run the command.

## Create help-desk tickets and keep the failures

`examples\tickets.jsonl` is one JSON object per line:

```text
{"ticket":101,"customer":"Ann","text":"Cannot log in"}
{"ticket":102,"customer":"Ben","text":"Invoice total is wrong"}
```

`BEARER ENV` reads the token when each request is sent. `(end ?)` lets the
secondary output take the failures without a `?` inside the URL. Successful
creates go to `created.jsonl`. Failures go to `failed.jsonl`.

```text
set HELPDESK_TOKEN=paste-the-token-here
pipe "(end ?) < examples\tickets.jsonl | h: http post https://helpdesk.example.com/api/tickets json bearer env HELPDESK_TOKEN retry 2 | > created.jsonl ? h: | > failed.jsonl"
```

## An HTML table from Wikipedia

`HTTP GET` with `LINES` fetches a page one HTML line per record. The
Wikipedia states-by-population example keeps the first table, drops the
tags, and prints the ten largest states:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | frtarget locate ,<table, | totarget locate ,</table>, | change ,<tr,~<tr, | change ,<td,@<td, | change ,<th,@<th, | split before string ,<, | split after string ,>, | nfind < | join * | split ~ | zone 2.1 verify /0123456789/ | take 10 | spec fieldseparator @ field 2 1.4 right field 3 strip 7 field 4 23.12 right field 5 37.12 right field 6 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
```

The walkthrough, two more pipes (states that lost people, and all fifty
sorted to `states.csv`), and a compact table you can read without a
network are in
[examples/wikipedia-population/README.md](../examples/wikipedia-population/README.md).
