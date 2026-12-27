# Talking to the outside world

Some stages send records out of the machine and bring replies back. `HTTP`
makes a web request for a URL, or one request for each input record.
`LLM` sends a prompt to a language model, or one prompt per input record.
Both write the reply as records the rest of the pipeline can read.

This page is the user reference for `HTTP` and `LLM`. How the worker thread
and secrets are built is in
[design/outside-world-stages.md](design/outside-world-stages.md).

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

## HTTP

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
Records pane. `HTTPS_PROXY` and `NO_PROXY` are honoured. Redirects on the
same origin keep those headers. A redirect to another host, or from HTTPS
to HTTP, drops `Authorization`, `Cookie`, `api-key`, and any other
credential or environment-loaded header so the secret stays with the host
you named.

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
Wikipedia states-by-population example uses `HTMLTABLE` on the first table
and prints the ten largest states:

```text
pipe "http get https://en.wikipedia.org/wiki/List_of_U.S._states_and_territories_by_population lines | htmltable | zone 1.1 verify /0123456789/ | take 10 | spec fieldseparator tab field 1 1.4 right field 2 strip 7 field 3 23.12 right field 4 37.12 right field 5 50.5 right | preface strliteral /Rank  State              2025 est.   2020 census Seats/ | console"
```

The walkthrough, two more pipes (states that lost people, and all fifty
sorted to `states.csv`), and a compact table you can read without a
network are in
[examples/wikipedia-population/README.md](../examples/wikipedia-population/README.md).

## LLM

`LLM` asks a language model for a reply. As the first stage it makes one
call. Later in a pipeline it makes one call per input record. The prompt
is a delimited string, so a whole pipeline still fits in one double-quoted
Command Prompt string.

There is no cache in this version. Opening a graph in the GUI does not
call a model. Step and Run do.

### Syntax diagram

```text
LLM provider:model dstring
    [JSON] [INTO $field]
    [SYSTEM dstring]
    [KEY ENV variable | TOKEN ENV variable]
    [ENDPOINT url]
    [TIMEOUT seconds] [RETRY n] [PARALLEL n] [LIMIT n]
```

### Providers

The first operand is `provider:model`. The split is on the first colon, so
an Ollama tag such as `llama3.2:latest` stays part of the model name. An
OpenRouter id such as `anthropic/claude-sonnet-4` or
`meta-llama/llama-3.3-70b-instruct:free` stays part of the model name too.

| Provider | Spelling | Default host | Key |
|---|---|---|---|
| OpenAI | `openai:<model>` | `https://api.openai.com/v1` | `OPENAI_API_KEY` |
| Azure OpenAI | `azure:<deployment>` | `AZURE_OPENAI_ENDPOINT` plus `/openai/v1` (Azure OpenAI v1 API) | `AZURE_OPENAI_API_KEY` |
| Ollama | `ollama:<model>` | `http://localhost:11434/v1` | none |
| OpenRouter | `openrouter:<model>` | `https://openrouter.ai/api/v1` | `OPENROUTER_API_KEY` |

All four use the OpenAI-compatible chat completions API. `ENDPOINT url`
points at another OpenAI-compatible root, such as
`http://127.0.0.1:11434/v1`. Requests go to `{url}/chat/completions`. If
the url already ends with `/chat/completions`, it is used as-is.

`ENDPOINT` does not send `OPENAI_API_KEY`, `AZURE_OPENAI_API_KEY`, or
`OPENROUTER_API_KEY`. Those keys stay with that provider's own host. If
the other host needs a key, pass `KEY ENV` (or `TOKEN ENV`) with a
variable that holds that host's key, not the provider's production key.
Ollama still needs no key unless you pass one.

`KEY ENV variable` or `TOKEN ENV variable` names another environment
variable for the key. A literal key on the command line is rejected. Key
values never appear in messages, the trace, or the GUI Records pane.

`set OPENAI_API_KEY=paste-the-key-here` before a command that talks to
OpenAI's own host. Azure on its own host needs `AZURE_OPENAI_API_KEY` and
`AZURE_OPENAI_ENDPOINT` (the resource root, for example
`https://myres.openai.azure.com`). OpenRouter on its own host needs
`OPENROUTER_API_KEY`. Ollama needs no key.

### What the operands do

The prompt is a delimited string (`/text/`). `{$field}` inside it is
replaced by that field, including nested paths such as `$address.city`,
following the field-path rules in [json-and-fields.md](json-and-fields.md).
`{record}` inserts the whole record. Any other `{` is copied as written,
so a JSON example such as `{"customer":"Ann","city":"Boston"}` stays in
the prompt. You can mix the two, as in `Return objects like {"customer":"Ann"} for {$review_text}`. If the prompt has no placeholder, the input record
is appended after a newline.

As the first stage, `LLM` makes one call and writes the reply as one
record per line. With `json`, it asks the model for a JSON object
`{"records":[...]}` (OpenAI JSON mode needs a top-level object) and
writes one record per object in that array. A bare array of objects, a
single object, or another wrapper whose only field is an array of objects
are accepted too. A fenced JSON block is accepted.

Later in a pipeline, the default is to write the reply in place of the
input record, as one record. `into $field` keeps the original JSON object
and adds the reply as that field. `json` asks for a JSON object and merges
its fields into the input record (a later field with the same name
replaces the earlier one). `json` plus `into $field` parses the reply as
JSON and stores it in that field, rather than merging.

`into $field` and `json` merge both need a JSON object on input. Plain
text fails with a clear message: use `into $field` only on objects, or
omit `json` to replace the record with the reply. `into $field` as the
first stage fails, because there is no input record to keep.

`system <delimited text>` adds a standing system instruction.

The primary output gets successful replies. The secondary output gets one
JSON record per failure, with `input`, `url`, `status`, and `error`.
Request errors, refusals, content filtering, and invalid JSON when `json`
was requested all go there. When the secondary output is not connected,
the first failure fails the stage and names the stage position.

`RETRY n` retries on connection errors, on 429 (and respects
`Retry-After`), and on 5xx, with backoff. `TIMEOUT seconds` is per request
(the default is 60). `PARALLEL n` runs up to n calls at once and still
writes replies in input order. The default is one call at a time. In the
GUI, stepping sends one request per step, and `PARALLEL` drops to 1 while
stepping. Stop and cancellation are honoured; the dispatcher is not
blocked.

`LIMIT n` caps the number of model calls in one run, including retries.
The default is 1000. If another call would be needed after that, the stage
writes the replies it already paid for, in input order, then fails with a
clear error rather than dropping those records.

### Five fictional customers as JSON objects

This first-stage pipeline asks Ollama for JSON and prints one object per
line. The stage asks the model for `{"records":[...]}` and unwraps that
array, so OpenAI and Azure JSON mode (a top-level object) still yield one
record per customer. The model is running on this machine. The block
below is a sample of the shape of the output; a live model writes its own
customers.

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

### Sentiment on each review in a CSV file

`examples\reviews.csv` has the review text and a star rating:

```text
review_text,stars
The marina office was helpful and the slip was clean,5
The fuel dock ran out of diesel on Saturday,2
```

The pipeline reads those rows, asks Azure OpenAI for a short sentiment
label, and keeps the original fields. `into $sentiment` adds the reply as
a new field. The sentiments in that block are a sample of the shape of
the output.

```text
set AZURE_OPENAI_API_KEY=paste-the-key-here
set AZURE_OPENAI_ENDPOINT=https://myres.openai.azure.com
pipe "< examples\reviews.csv | csv | llm azure:my-deployment /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
```

```text
{"review_text":"The marina office was helpful and the slip was clean","stars":5,"sentiment":"positive"}
{"review_text":"The fuel dock ran out of diesel on Saturday","stars":2,"sentiment":"negative"}
```

### Sentiment through OpenRouter

The same reviews file, with an OpenRouter model. The id after
`openrouter:` is passed through unchanged, including the slash.

```text
set OPENROUTER_API_KEY=paste-the-key-here
pipe "< examples\reviews.csv | csv | llm openrouter:anthropic/claude-sonnet-4 /Rate the sentiment of this review: {$review_text}/ into $sentiment | console"
```

```text
{"review_text":"The marina office was helpful and the slip was clean","stars":5,"sentiment":"positive"}
{"review_text":"The fuel dock ran out of diesel on Saturday","stars":2,"sentiment":"negative"}
```

### Another OpenAI-compatible host

`ENDPOINT` points the request at another host. It does not send
`OPENAI_API_KEY`, `AZURE_OPENAI_API_KEY`, or `OPENROUTER_API_KEY`. Ollama
on this machine needs no key:

```text
pipe "llm ollama:llama3.2 /Say hello in one line/ endpoint http://127.0.0.1:11434/v1 | console"
```

If that host needs its own key, pass `KEY ENV` with a variable for that
host. Do not point `ENDPOINT` at a local server and pass
`OPENAI_API_KEY`.

```text
set LOCAL_LLM_KEY=paste-the-key-here
pipe "llm openai:local-model /Say hello in one line/ key env LOCAL_LLM_KEY endpoint http://127.0.0.1:8080/v1 | console"
```

The GUI lists LLM under Device drivers, next to HTTP. It has one input and
two outputs. Successful replies go to the primary output. Failures go to
the secondary output when that connection is used. Drop it at the start of
a graph to make one call, or after another stage to call once per record.
Opening the graph does not call a model; Step and Run do.
