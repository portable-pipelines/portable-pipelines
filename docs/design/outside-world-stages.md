# Outside-world stages

**Audience:** people extending Portable Pipelines with stages that call the
network

User-facing reference for `HTTP` and `LLM`: [`../outside-world.md`](../outside-world.md).
Listed under Additional stages in [`../STATUS.md`](../STATUS.md).

This note covers the shared network layer and the rules every outside-world
stage follows. `HTTP` is the first stage on that layer. `LLM` uses the same
client. `mcp` will too.

## Worker thread

Stages run as coroutines on one dispatcher thread. A blocking HTTP call on
that thread would freeze every other stage, the GUI Stop button, and
PIPESTOP.

`pipe-net` holds a `Worker`: a pool of blocking threads, a request channel,
and a result channel. The stage submits work, then polls `try_recv` and parks
with `StageCtx::wait_until` until a result arrives. That wait is a short
deadline, so other stages keep running and the GUI does not treat HTTP as a
Python or REXX helper.

`PARALLEL n` is the size of the pool. Results are tagged with a sequence
number so the stage can write them in input order. While the GUI is stepping,
`StageCtx::debug_stepping` is true and the stage treats `PARALLEL` as 1, so
each request lines up with a step. Stop and PIPESTOP set a cancel flag; the
leftover threads finish when the current ureq timeout expires.

## Secrets

Tokens come from environment variables (`HEADER key ENV variable` and
`BEARER ENV variable`). The value is read when the request is sent. A
`Secret` type never prints the value: `Debug` and `Display` show `***`.

A literal value for `Authorization`, `Cookie`, `Proxy-Authorization`, or a
header whose name contains `key`, `token`, or `secret` is an operand error
that points at `HEADER key ENV variable`.

A `Redactor` remembers the values that were read and replaces them with
`***` in messages, trace lines, `ENVELOPE` headers, error text, and record
bytes the GUI Records pane would show.

The shared client follows redirects itself. Credential headers — names
that `header_is_sensitive` matches, plus any value loaded from `ENV` or
`BearerEnv` — are kept only when the next URL has the same origin
(scheme, host, and port). They are dropped on a cross-origin hop and on
an HTTPS-to-HTTP downgrade. `Authorization` and `Cookie` are included in
that set; so is Azure OpenAI's `api-key`. Ordinary headers such as
`Accept` still follow.

`HTTPS_PROXY` and `NO_PROXY` are read when the HTTP client is built.

## Secondary output

Primary output carries successful replies. The secondary output carries one
JSON object per failure, with the input record, the URL, the status, and an
error string. When that stream is not connected, the first failure calls
`ctx.fail` with a message that includes the stage position, the same way
GETFILES does for a missing file.

## Feature flags

| Flag | Default | What it includes |
|---|---|---|
| `http` | on | `pipe-net` and the `HTTP` stage, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |
| `llm` | on | the `LLM` stage, in `pipe-stages`, `pipe-cli`, and `pipe-gui` (uses `pipe-net`) |
| `parquet` | on | the `PARQUET` reader and writer, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |
| `arrow` | on | the `ARROW` reader and writer, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |
| `sqlite` | on | the `SQLITE` reader and writer, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |
| `excel` | on | the `EXCEL` reader and writer, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |
| `gsheets` | on | the `GSHEETS` reader and writer, in `pipe-stages`, `pipe-cli`, and `pipe-gui` |

Release archives and `pipe-gui` ship with `http`, `llm`, `parquet`, `arrow`, `sqlite`, `excel`, and `gsheets` on. A build can
leave them out with `--no-default-features`. `cargo build -p pipe-cli --no-default-features --features http` keeps HTTP and drops LLM, Parquet, Arrow, SQLite, Excel, and Google Sheets.

## TLS

The client is ureq 3 with rustls and the ring cryptography provider. There is
no OpenSSL. Trust roots come from the operating system through
`rustls-platform-verifier`, so a machine that inspects HTTPS (a corporate TLS
proxy) can still complete requests. On a target where that verifier is not
available, the Mozilla list from `webpki-roots` is used instead.

## Tests

An in-process mock server on `127.0.0.1` (a `TcpListener` on a thread) serves
canned answers. Rust tests drive pipelines against it. CI never opens a
connection to the public internet.
