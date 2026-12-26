# Docs

Public documentation that ships in the git tree and in the release
archives (IBM PDFs under `reference/` stay out of the zip).

## Start here

- [The Portable Pipelines GUI](gui.md) — `pipe --gui`. Tutorial,
  walkthroughs, reference, glossary, FAQ.
- [JSON rows, CSV, Parquet, Arrow, SQLite, Excel, and Google Sheets](json-and-fields.md) —
  named fields, `$amount`, CSV in and out, and Parquet, Arrow, SQLite,
  Excel, and Google Sheets as JSON rows. A bakery walkthrough that reads
  Excel, writes SQLite and Arrow, and shows a Google Sheets write is
  [examples/sales-rollup/README.md](../examples/sales-rollup/README.md).
- [Talking to the outside world](outside-world.md) — the `HTTP` and `LLM` stages.
  An HTML table from Wikipedia is
  [examples/wikipedia-population/README.md](../examples/wikipedia-population/README.md).
- [HTML tags, character references, and tables](html-text.md) — `UNTAG`,
  `HTMLDECODE`, `HTMLENCODE`, and `HTMLTABLE`.
- [What works today](STATUS.md) — built-in stages against the Author’s
  Edition catalog.
- [Pipeline examples](examples-reference.md) — harvested `pipe "…"`
  catalog. The short tour is [examples/README.md](../examples/README.md).

## Portable Pipelines GUI (several pages)

- [The Portable Pipelines GUI](gui.md) — welcome, launch, map of the window
- [A first pipeline](gui/first-pipeline.md) — three fruits and LOCATE
- [Worked walkthroughs](gui/walkthroughs.md) — secondary streams, SORT,
  Python/REXX, CSV, marina
- [Reference](gui/reference.md) — every control
- [Glossary](gui/glossary.md) — every mark, badge, and label
- [FAQ and troubleshooting](gui/faq.md) — why zzz, renderer notes

## Releases and packaging

- [Releasing](releasing.md)
- [Packaging](packaging.md)
- [v0.2.3 release notes](release-notes-v0.2.3.md)
- [v0.2.2 release notes](release-notes-v0.2.2.md)
- [v0.2.1 release notes](release-notes-v0.2.1.md)
- [v0.2.0 release notes](release-notes-v0.2.0.md)
- [Changelog](../CHANGELOG.md)

## Design notes

- [JSON rows](design/json-rows.md)
- [Outside-world stages](design/outside-world-stages.md)
- [Python stages](design/python-stages.md)
- [REXX variable pool](design/rexx-variable-pool.md)
- [Named stream identifiers](design/named-stream-identifiers.md)
- [ADDPIPE topology](design/addpipe-topology.md)
- [Regina out of process](design/regina-out-of-process.md)

## Other

- [Builtins roadmap](builtins-roadmap.md)
- [Author’s Edition map](reference/authors-edition-map.md)
- [Reference PDFs](reference/README.md) — local IBM documents, not in
  the release zip
