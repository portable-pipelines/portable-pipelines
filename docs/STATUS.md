# What Portable Pipelines can do today

Portable Pipelines is a portable implementation of IBM CMS Pipelines for Windows, macOS, and Linux. If you already use CMS Pipelines, or you are wondering whether this port can do a job you have in mind, this page is the public picture of what works today.

The Author's Edition is John Hartmann's reference for CMS/TSO Pipelines. This page is measured against Author's Edition 1.1.11 (SL26-0018-05), including its catalog of built-in programs (Appendix A / Chapter 19).

The numbers below match this project's coverage of the Author's Edition catalog of 254 built-in programs. Stage names are the IBM names, written in uppercase. Detailed tables are grouped by what a stage helps you do. The glance tables at the top are alphabetical, so you can find a name quickly.

Records here are bytes. On a PC or Unix host that usually means ordinary host text, not EBCDIC. File stages take a host path such as `notes.txt` or `/tmp/out`, not a CMS file name of the form `fn ft fm`.

The README shows how to download or build `pipe` and run a specification. The
Portable Pipelines GUI (`pipe --gui`) watches the same specification
as a graph: [docs/gui.md](gui.md).

## Symbols

The same marks are used in headings, summary tables, glance tables, and the detailed rows.

| Symbol | Status | Meaning |
|---|---|---|
| ✅ | Works | The stage behaves as the Author's Edition describes. |
| 🟡 | Works, with limits | The stage is present. The row names what is still missing. |
| 📅 | Planned | Coming. Nothing with this mark is available to run today. |
| ⛔ | Not planned | Mainframe-only. This port will not implement it. |
| ✍️ | Writing your own | A REXX or Python program you write and name in the pipeline. |
| 💡 | Ideas | A wish-list extension beyond the IBM catalog. Not a plan. |

Of those 254 catalog entries, plus the z/VM 6.1 FILE* and CRC names, **128** built-in programs work here today (✅ and 🟡 together). That is the IBM catalog count (primary names, documented synonyms excluded). Thirteen more stages, [JSON](#s-json), [CSV](#s-csv), [HTTP](#s-http), [UNTAG](#s-untag), [HTMLDECODE](#s-htmldecode), [HTMLENCODE](#s-htmlencode), [HTMLTABLE](#s-htmltable), [PARQUET](#s-parquet), [ARROW](#s-arrow), [SQLITE](#s-sqlite), [EXCEL](#s-excel), [GSHEETS](#s-gsheets), and [LLM](#s-llm), sit beside that catalog. **137** programs that depend on CMS, z/VM, or other mainframe facilities are ⛔ not planned. Nested CALLPIPE now streams for live callers, with limits noted under [CALLPIPE](#rexx-commands).

User-written REXX and Python stages sit beside that catalog; they are not extra IBM built-ins. REXX pipeline commands are counted separately: **23** are ✅ complete, **3** are 🟡 limited, and **0** are 📅 still to come.

### Status summary

| Status | Count | What it means |
|---|---|---|
| ✅ Works | part of the 128 | Behaves as the Author's Edition describes. |
| 🟡 Works, with limits | part of the 128 | Present and useful. Each detailed row names what is still missing. |
| ✅ and 🟡 together | **128** | IBM catalog primary names you can run today. |
| Additional stages | **13** | [JSON](#s-json), [CSV](#s-csv), [HTTP](#s-http), [UNTAG](#s-untag), [HTMLDECODE](#s-htmldecode), [HTMLENCODE](#s-htmlencode), [HTMLTABLE](#s-htmltable), [PARQUET](#s-parquet), [ARROW](#s-arrow), [SQLITE](#s-sqlite), [EXCEL](#s-excel), [GSHEETS](#s-gsheets), and [LLM](#s-llm), beside the IBM catalog. |
| 📅 Planned | multi-stream Python | Coming. Nothing in that section runs today. |
| ⛔ Not planned | **137** programs, shown as **16** families | Mainframe-only. This port will not implement them. |
| ✍️ REXX pipeline commands | **23** ✅, **3** 🟡, **0** 📅 | Commands inside a REXX stage. Counted separately from the 254. |

### All stages at a glance

Implemented stages, A to Z. The mark is the status. The name jumps to the detailed row.

| Stage | Stage | Stage |
|---|---|---|
| 🟡 [`<`](#s-lt) | 🟡 [`>`](#s-gt) | 🟡 [`>>`](#s-gtgt) |
| ✅ [64DECODE](#s-64decode) | ✅ [64ENCODE](#s-64encode) | ✅ [ABBREV](#s-abbrev) |
| ✅ [AGGRC](#s-aggrc) | ✅ [ALL](#s-all) | ✅ [APPEND](#s-append) |
| ✅ [BEAT](#s-beat) | ✅ [BETWEEN](#s-between) | ✅ [BUFFER](#s-buffer) |
| ✅ [CASEI](#s-casei) | 🟡 [CHANGE](#s-change) | ✅ [CHOP](#s-chop) |
| ✅ [COLLATE](#s-collate) | ✅ [COMBINE](#s-combine) | 🟡 [COMMAND](#s-command) |
| ✅ [CONSOLE](#s-console) | ✅ [COPY](#s-copy) | ✅ [COUNT](#s-count) |
| 🟡 [CRC](#s-crc) | ✅ [DAM](#s-dam) | 🟡 [DATECONVERT](#s-dateconvert) |
| ✅ [DEAL](#s-deal) | 🟡 [DEBLOCK](#s-deblock) | ✅ [DELAY](#s-delay) |
| ✅ [DIGEST](#s-digest) | 🟡 [DISK](#s-disk) | 🟡 [DROP](#s-drop) |
| ✅ [DUPLICATE](#s-duplicate) | ✅ [ELASTIC](#s-elastic) | ✅ [EOFBACK](#s-eofback) |
| ✅ [ESCAPE](#s-escape) | ✅ [FANIN](#s-fanin) | ✅ [FANINANY](#s-faninany) |
| ✅ [FANINTWO](#s-fanintwo) | ✅ [FANOUT](#s-fanout) | ✅ [FANOUTWO](#s-fanoutwo) |
| 🟡 [FILEBACK](#s-fileback) | 🟡 [FILEFAST](#s-filefast) | 🟡 [FILERAND](#s-filerand) |
| 🟡 [FILESLOW](#s-fileslow) | 🟡 [FILEUPDATE](#s-fileupdate) | ✅ [FILLUP](#s-fillup) |
| ✅ [FIND](#s-find) | ✅ [FRLABEL](#s-frlabel) | ✅ [FRTARGET](#s-frtarget) |
| ✅ [GATE](#s-gate) | ✅ [GATHER](#s-gather) | 🟡 [GETFILES](#s-getfiles) |
| 🟡 [GREG2SEC](#s-greg2sec) | ✅ [HOLE](#s-hole) | ✅ [HTTPSPLIT](#s-httpsplit) |
| ✅ [IF](#s-if) | ✅ [INSERT](#s-insert) | ✅ [INSIDE](#s-inside) |
| ✅ [INSTORE](#s-instore) | ✅ [JOIN](#s-join) | ✅ [JOINCONT](#s-joincont) |
| ✅ [JUXTAPOSE](#s-juxtapose) | ✅ [LITERAL](#s-literal) | 🟡 [LOCATE](#s-locate) |
| ✅ [LOOKUP](#s-lookup) | ✅ [MERGE](#s-merge) | ✅ [NFIND](#s-nfind) |
| 🟡 [NLOCATE](#s-nlocate) | ✅ [NOEOFBACK](#s-noeofback) | ✅ [NOT](#s-not) |
| ✅ [NOTINSIDE](#s-notinside) | ✅ [OUTSIDE](#s-outside) | ✅ [OUTSTORE](#s-outstore) |
| ✅ [OVERLAY](#s-overlay) | ✅ [PAD](#s-pad) | ✅ [PARCEL](#s-parcel) |
| ✅ [PICK](#s-pick) | 🟡 [PIPCMD](#s-pipcmd) | 🟡 [PIPESTOP](#s-pipestop) |
| ✅ [PREDSELECT](#s-predselect) | ✅ [PREFACE](#s-preface) | ✅ [QPDECODE](#s-qpdecode) |
| ✅ [QPENCODE](#s-qpencode) | ✅ [RANDOM](#s-random) | ✅ [RETAB](#s-retab) |
| ✅ [REVERSE](#s-reverse) | ✅ [REXXVARS](#s-rexxvars) | 🟡 [RUNPIPE](#s-runpipe) |
| 🟡 [SEC2GREG](#s-sec2greg) | ✅ [SNAKE](#s-snake) | 🟡 [SORT](#s-sort) |
| ✅ [SPACE](#s-space) | 🟡 [SPEC](#s-spec) | ✅ [SPILL](#s-spill) |
| ✅ [SPLIT](#s-split) | 🟡 [STACK](#s-stack) | ✅ [STEM](#s-stem) |
| ✅ [STRFIND](#s-strfind) | ✅ [STRFRLABEL](#s-strfrlabel) | ✅ [STRIP](#s-strip) |
| ✅ [STRLITERAL](#s-strliteral) | ✅ [STRNFIND](#s-strnfind) | 🟡 [STRTOLABEL](#s-strtolabel) |
| 🟡 [STRWHILELABEL](#s-strwhilelabel) | 🟡 [SUBCOM](#s-subcom) | ✅ [SUBSTRING](#s-substring) |
| ✅ [SYNCHRONISE](#s-synchronise) | 🟡 [SYSVAR](#s-sysvar) | 🟡 [TAKE](#s-take) |
| ✅ [THREEWAY](#s-threeway) | 🟡 [TIMESTAMP](#s-timestamp) | ✅ [TOKENISE](#s-tokenise) |
| 🟡 [TOLABEL](#s-tolabel) | ✅ [TOTARGET](#s-totarget) | ✅ [UNIQUE](#s-unique) |
| ✅ [UNTAB](#s-untab) | ✅ [UPDATE](#s-update) | ✅ [URLDEBLOCK](#s-urldeblock) |
| ✅ [VAR](#s-var) | ✅ [VARDROP](#s-vardrop) | ✅ [VARFETCH](#s-varfetch) |
| ✅ [VARLOAD](#s-varload) | ✅ [VARSET](#s-varset) | ✅ [VERIFY](#s-verify) |
| 🟡 [WHILELABEL](#s-whilelabel) | ✅ [WILDCARD](#s-wildcard) | 🟡 [XLATE](#s-xlate) |
| ✅ [XRANGE](#s-xrange) | 🟡 [ZONE](#s-zone) | |

Also planned: 📅 [multi-stream Python](#python-multistream). Streaming CALLPIPE for live callers, including a Regina helper and STEM/VAR, is in [REXX pipeline commands](#rexx-commands). ADDPIPE is a real add to the running set. Named stream identifiers are in [FANOUT](#s-fanout), [FANIN](#s-fanin), and those same commands.

✍️ REXX pipeline commands (inside a REXX stage, not built-in programs):

| Command | Command | Command |
|---|---|---|
| ✅ [ADDPIPE](#rexx-commands) | ✅ [ADDSTREAM](#rexx-commands) | 🟡 [BEGOUTPUT](#rexx-commands) |
| 🟡 [CALLPIPE](#rexx-commands) | ✅ [COMMIT](#rexx-commands) | ✅ [EOFREPORT](#rexx-commands) |
| ✅ [GETRANGE](#rexx-commands) | ✅ [ISSUEMSG](#rexx-commands) | ✅ [MAXSTREAM](#rexx-commands) |
| ✅ [MESSAGE](#rexx-commands) | 🟡 [NOCOMMIT](#rexx-commands) | ✅ [OUTPUT](#rexx-commands) |
| ✅ [PEEKTO](#rexx-commands) | ✅ [READTO](#rexx-commands) | ✅ [RESOLVE](#rexx-commands) |
| ✅ [REXX command](#rexx-commands) | ✅ [SCANRANGE](#rexx-commands) | ✅ [SCANSTRING](#rexx-commands) |
| ✅ [SELECT](#rexx-commands) | ✅ [SETRC](#rexx-commands) | ✅ [SEVER](#rexx-commands) |
| ✅ [SHORT](#rexx-commands) | ✅ [STAGENUM](#rexx-commands) | ✅ [STREAMNUM](#rexx-commands) |
| ✅ [STREAMSTATE](#rexx-commands) | ✅ [SUSPEND](#rexx-commands) | |

User-written programs: ✍️ [REXX stages](#rexx-stages), ✍️ [Python stages](#python-stages).

Additional stages: [JSON](#s-json), [CSV](#s-csv), [HTTP](#s-http), [UNTAG](#s-untag), [HTMLDECODE](#s-htmldecode), [HTMLENCODE](#s-htmlencode), [HTMLTABLE](#s-htmltable), [PARQUET](#s-parquet), [ARROW](#s-arrow), [SQLITE](#s-sqlite), [EXCEL](#s-excel), [GSHEETS](#s-gsheets), [LLM](#s-llm).

⛔ Mainframe-only families (137 programs, not listed one by one):

| Family | Family | Family |
|---|---|---|
| ⛔ [CMS minidisk and SFS](#f-cms-minidisk-and-sfs) | ⛔ [MVS datasets and PDS](#f-mvs-datasets-and-pds) | ⛔ [OpenExtensions / HFS](#f-openextensions-hfs) |
| ⛔ [3270 and fullscreen](#f-3270-and-fullscreen) | ⛔ [Tape and unit record](#f-tape-and-unit-record) | ⛔ [Track and CKD](#f-track-and-ckd) |
| ⛔ [CP, CMS, and TSO command stages](#f-cp-cms-and-tso-command-stages) | ⛔ [CP services](#f-cp-services) | ⛔ [TCP / UDP and the resolver](#f-tcp-udp-and-the-resolver) |
| ⛔ [SQL / DB2](#f-sql-db2) | ⛔ [ISPF, XEDIT, and HLASM](#f-ispf-xedit-and-hlasm) | ⛔ [IUCV, VMCF, and storage peek](#f-iucv-vmcf-and-storage-peek) |
| ⛔ [DFSORT, IEBCOPY, and maclib](#f-dfsort-iebcopy-and-maclib) | ⛔ [File-status, loader tables, and service commands](#f-file-status-loader-tables-and-service-commands) | ⛔ [EBCDIC transforms](#f-ebcdic-transforms) |
| ⛔ [Niche mainframe record formats](#f-niche-mainframe-record-formats) | | |

---

<a id="works"></a>
## ✅ Works

These stages behave as the Author's Edition describes.

### Console and generated records

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-console"></a>CONSOLE | Reads the terminal when it is first, or writes the terminal and copies records through when it is not. | Also TERMINAL. CMS-only fullscreen options are rejected. |
| ✅ <a id="s-literal"></a>LITERAL | Writes one argument record, then copies its input. | An omitted argument writes a null record. A cascade writes in reverse order. |
| ✅ <a id="s-strliteral"></a>STRLITERAL | The delimited-string form of LITERAL, with PREFACE, APPEND, or IFEMPTY. | Default is PREFACE. |
| ✅ <a id="s-xrange"></a>XRANGE | Writes one record that is an inclusive range of characters. | Must be first. With no argument it writes every byte from X'00' through X'FF'. |
| ✅ <a id="s-random"></a>RANDOM | Writes 4-byte random values until the output closes. | Must be first. Uses the host clock when you omit the seed. |

### Selecting records

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-between"></a>BETWEEN | Keeps records from one label through another, labels included. | |
| ✅ <a id="s-inside"></a>INSIDE | Keeps records between two labels, labels excluded. | |
| ✅ <a id="s-notinside"></a>NOTINSIDE | The converse of INSIDE. | Also NINSIDE. |
| ✅ <a id="s-outside"></a>OUTSIDE | The converse of BETWEEN. | |
| ✅ <a id="s-pick"></a>PICK | Selects records by a string or numeric comparison of two fields or strings. | |
| ✅ <a id="s-find"></a>FIND | Selects records that match an XEDIT FIND string. | |
| ✅ <a id="s-nfind"></a>NFIND | The converse of FIND. | Also NOTFIND. |
| ✅ <a id="s-frlabel"></a>FRLABEL | Copies from the first prefix match through the end of the file. | Also FROMLABEL. |
| ✅ <a id="s-strfind"></a>STRFIND | FIND with a delimited string, hex, or binary argument. | |
| ✅ <a id="s-strnfind"></a>STRNFIND | The converse of STRFIND. | |
| ✅ <a id="s-strfrlabel"></a>STRFRLABEL | FRLABEL with a delimited string. | Also STRFROMLABEL. |
| ✅ <a id="s-abbrev"></a>ABBREV | Selects records whose first word is an abbreviation of the argument. | |
| ✅ <a id="s-verify"></a>VERIFY | Selects records that contain only characters from a given set. | |
| ✅ <a id="s-all"></a>ALL | Selects records that match a boolean combination of substring tests. | |
| ✅ <a id="s-wildcard"></a>WILDCARD | Selects records that match a `*` / `%` pattern. | |
| ✅ <a id="s-frtarget"></a>FRTARGET | Copies from the first record selected by another stage through the end of the file. | Also FROMTARGET. |
| ✅ <a id="s-totarget"></a>TOTARGET | Copies through the first record selected by another stage. | |
| ✅ <a id="s-casei"></a>CASEI | Runs another stage with case-insensitive matching and writes the original records. | |
| ✅ <a id="s-not"></a>NOT | Runs another stage and swaps its primary and secondary outputs. | |

### Changing and reshaping records

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-strip"></a>STRIP | Removes leading and trailing characters or strings. | Default is both ends, blank. |
| ✅ <a id="s-split"></a>SPLIT | Breaks records at a target. | |
| ✅ <a id="s-join"></a>JOIN | Joins records back together. | |
| ✅ <a id="s-joincont"></a>JOINCONT | Joins continuation lines. | |
| ✅ <a id="s-chop"></a>CHOP | Truncates records and can send the remainder to a second output. | Also TRUNCATE. |
| ✅ <a id="s-duplicate"></a>DUPLICATE | Writes extra copies of each record. | |
| ✅ <a id="s-insert"></a>INSERT | Inserts a string before or after a field. | |
| ✅ <a id="s-pad"></a>PAD | Pads short records on the left or right. | |
| ✅ <a id="s-reverse"></a>REVERSE | Reverses the bytes of each record. | |
| ✅ <a id="s-retab"></a>RETAB | Replaces runs of blanks with tab characters. | Converse of UNTAB. |
| ✅ <a id="s-untab"></a>UNTAB | Replaces tab characters with blanks. | Converse of RETAB. |
| ✅ <a id="s-snake"></a>SNAKE | Lays records into columns, down then across. | |
| ✅ <a id="s-space"></a>SPACE | Collapses delimiter runs the way REXX SPACE does. | |
| ✅ <a id="s-tokenise"></a>TOKENISE | Splits a record into tokens. | Also TOKENIZE. |
| ✅ <a id="s-substring"></a>SUBSTRING | Writes a chosen range of each record. | |
| ✅ <a id="s-spill"></a>SPILL | Splits long lines at word boundaries. | |

### Sorting, matching, and counting

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-count"></a>COUNT | Counts characters, words, lines, or the shortest and longest records. | At least one keyword is required. |
| ✅ <a id="s-unique"></a>UNIQUE | Discards or keeps adjacent duplicates. | |
| ✅ <a id="s-collate"></a>COLLATE | Collates a master stream with a detail stream. | Comparison is host byte order. `$field` keys work (SPEC display text). |
| ✅ <a id="s-merge"></a>MERGE | Merges already-ordered streams. | Up to ten inputs. Comparison is host byte order. |
| ✅ <a id="s-lookup"></a>LOOKUP | Looks up details against a reference by key. | `$field` keys work (SPEC display text). |

### Combining, splitting, and controlling streams

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-buffer"></a>BUFFER | Holds records until the end of the file, or repeats null-delimited subfiles. | |
| ✅ <a id="s-instore"></a>INSTORE | Holds records until the end of the file and writes one opaque token. REVERSE stores them so OUTSTORE writes last record first. | The token is unique per buffer and is only useful to OUTSTORE. Works across CALLPIPE in the same process. Ends if the output is not connected. CMS ALET / PGMLIST are not implemented. |
| ✅ <a id="s-outstore"></a>OUTSTORE | Reads an INSTORE token and writes the stored records, then releases the buffer. | A record that is not a token is an error. Does not delay records. |
| ✅ <a id="s-fanout"></a>FANOUT | Copies each record to every connected output, or only to a listed set of stream identifiers. | STOP ALLEOF, ANYEOF, and a count work. A list of numbers or names (`FANOUT LEFT RIGHT`) writes only to those streams. A new name is bound on first use. |
| ✅ <a id="s-fanin"></a>FANIN | Reads listed input streams in order (or every connected input, primary first). | The list may be numbers or names. A new name is bound on first use. |
| ✅ <a id="s-faninany"></a>FANINANY | Reads whichever input has a record ready. | STRICT is accepted. There is no identifier list. |
| ✅ <a id="s-fanintwo"></a>FANINTWO | Two-stream fan-in; the secondary input has priority. | |
| ✅ <a id="s-fanoutwo"></a>FANOUTWO | Copies each record to both outputs. | End-of-file on the primary output travels backwards. |
| ✅ <a id="s-fillup"></a>FILLUP | Writes to the next output when the current one fills up. | |
| ✅ <a id="s-threeway"></a>THREEWAY | Splits each record onto three outputs (prefix, range, rest). | Also 3WAY. |
| ✅ <a id="s-deal"></a>DEAL | Sends records to output streams by round-robin, key, or stream id. | Stream identifiers may be a number or a name (PRIMARY, SECONDARY, TERTIARY, or a name defined on that stage). |
| ✅ <a id="s-gather"></a>GATHER | The converse of DEAL: gathers records from input streams. | Stream identifiers may be a number or a name, the same as DEAL. |
| ✅ <a id="s-hole"></a>HOLE | Reads every connected input and writes nothing. | |
| ✅ <a id="s-copy"></a>COPY | Consumes each record, then writes it (one-record delay). | |
| ✅ <a id="s-preface"></a>PREFACE | Runs a nested pipeline first, then copies the primary input. | |
| ✅ <a id="s-append"></a>APPEND | Copies the primary input, then runs a nested pipeline. | |
| ✅ <a id="s-elastic"></a>ELASTIC | Buffers so a pipeline is less likely to stall. | |
| ✅ <a id="s-gate"></a>GATE | Passes higher streams until a primary record arrives, then stops. | |
| ✅ <a id="s-if"></a>IF | Runs a selection stage as an if-then or if-then-else. | |
| ✅ <a id="s-dam"></a>DAM | Waits for a primary record, then stops every stream pair. | Converse of GATE. |
| ✅ <a id="s-juxtapose"></a>JUXTAPOSE | Holds each primary record and prefixes it to each following secondary record. | |
| ✅ <a id="s-synchronise"></a>SYNCHRONISE | Waits for a record on every input, then copies one from each. | Also SYNCHRONIZE. |
| ✅ <a id="s-predselect"></a>PREDSELECT | Routes the original record after a test on copies. | |
| ✅ <a id="s-noeofback"></a>NOEOFBACK | Passes records while the output is connected; then consumes the rest. | Also NOTEOFBACK. |
| ✅ <a id="s-eofback"></a>EOFBACK | Copies through, then runs a nested output stage so end-of-file can travel backwards. | |
| ✅ <a id="s-aggrc"></a>AGGRC | Combines numeric return codes (most negative, otherwise the largest). | |
| ✅ <a id="s-overlay"></a>OVERLAY | Overlays columns from every connected input. | |
| ✅ <a id="s-combine"></a>COMBINE | Combines a run of records, bitwise or by FIRST/LAST column. | |
| ✅ <a id="s-parcel"></a>PARCEL | Cuts a byte stream into records using lengths from a second input. | |
| ✅ <a id="s-httpsplit"></a>HTTPSPLIT | Splits an HTTP stream into header records and a body. | ASCII by default. |
| ✅ <a id="s-update"></a>UPDATE | Applies a CMS-format UPDATE file from the secondary input onto a master. | Sequence numbers are host digits. |
| ✅ <a id="s-delay"></a>DELAY | Waits until a time of day or for an interval taken from each record. | Uses the host clock. |
| ✅ <a id="s-beat"></a>BEAT | Copies records and writes a marker on a second output when input is quiet. | Uses the host clock. |

### Encoding

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-64encode"></a>64ENCODE | MIME Base-64 encode. | ASCII alphabet. |
| ✅ <a id="s-64decode"></a>64DECODE | MIME Base-64 decode. | ASCII alphabet. |
| ✅ <a id="s-qpencode"></a>QPENCODE | MIME quoted-printable encode. | ASCII domain. |
| ✅ <a id="s-qpdecode"></a>QPDECODE | MIME quoted-printable decode. | ASCII domain. |
| ✅ <a id="s-digest"></a>DIGEST | Computes SHA-1, SHA-256, SHA-384, SHA-512, or MD5. | Software implementation. |
| ✅ <a id="s-escape"></a>ESCAPE | Prefixes listed characters with an escape character. | |
| ✅ <a id="s-urldeblock"></a>URLDEBLOCK | Splits form-urlencoded data into fields. | ASCII by default. |

### REXX variable pool

These stages share the Regina variable pool of a REXX program that is running as a pipeline stage. Use CALLPIPE from that program. They need Regina. When the program runs in the helper process, STEM and friends reach that pool from the parent through reverse SHV, so CALLPIPE stays live. They fail clearly when there is no REXX pool.

| Stage | What it does | Notes |
|---|---|---|
| ✅ <a id="s-stem"></a>STEM | When first, writes records from a stem (`name.0` is the count). When not first, stores records in `name.1`, `name.2`, … and sets `name.0`. | Regina and CALLPIPE. An unset or empty `name.0` is 0 records. |
| ✅ <a id="s-var"></a>VAR | When first, splits a variable on newline into records. When not first, joins records with newline. | Regina and CALLPIPE. |
| ✅ <a id="s-varset"></a>VARSET | Sets a variable to a delimited string (or empty) and copies records through. | Regina and CALLPIPE. |
| ✅ <a id="s-varfetch"></a>VARFETCH | Writes one variable as a single record. | Must be first. Regina and CALLPIPE. |
| ✅ <a id="s-rexxvars"></a>REXXVARS | Writes one `name value` record per visible variable. | Must be first. Regina and CALLPIPE. |
| ✅ <a id="s-varload"></a>VARLOAD | Sets variables from `name value` records. Copies through when an output is connected. | Regina and CALLPIPE. |
| ✅ <a id="s-vardrop"></a>VARDROP | Drops named REXX variables. Operand names are dropped first; each input record then drops the variable named by its first word. A name ending in `.` drops that stem. Copies through when an output is connected. | Regina and CALLPIPE. |

---

<a id="works-with-limits"></a>
## 🟡 Works, with limits

These stages are present and useful, with the missing piece named in each Limits cell.

### Reading and writing files

File stages take a **host path**, not a CMS `fn ft fm`.

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-disk"></a>DISK | First stage reads a file (a missing file is empty). Later it appends or creates the file and copies records through. | Host path only. CMS minidisk and SFS forms are not planned. |
| 🟡 <a id="s-lt"></a>`<` | Must be first. Reads a host file. | Host path only. A missing file is an error. |
| 🟡 <a id="s-gt"></a>`>` | Must not be first. Replaces or creates a host file and copies records through. | Host path only. |
| 🟡 <a id="s-gtgt"></a>`>>` | Must not be first. Appends to or creates a host file and copies records through. | Host path only. |
| 🟡 <a id="s-getfiles"></a>GETFILES | Reads host files whose names arrive on the input. Each non-blank record is a path. Contents are written as records the same way `<` does. | Host path only. A missing file is an error, or the path goes to the secondary output when that stream is connected. |
| 🟡 <a id="s-fileback"></a>FILEBACK | Must be first. Reads a host file last record first. | Host path only. Also DISKBACK. A missing file is an error. Ends if the output is not connected. |
| 🟡 <a id="s-filefast"></a>FILEFAST | Same as DISK: first stage reads (a missing file is empty); later it appends or creates and copies through. | Host path only. Also DISKFAST. CMS VARIABLE/FIXED and the secondary header overlay are not implemented. |
| 🟡 <a id="s-filerand"></a>FILERAND | Reads selected records or ranges from a host file. Operand ranges and input-record ranges (`n`, `n-m`, `n-*`, `*-m`, `*-*`, `n.count`) are honoured. RECNO (also NUMBER) prefixes a 10-column record number. | Host path only. Also DISKRAND. The file is indexed in memory. BLOCKED (CMS F-format) is rejected. A missing file is an error. |
| 🟡 <a id="s-fileslow"></a>FILESLOW | Like FILEFAST, with optional FROM recno to start reading or writing at that 1-based record. | Host path only. Also DISKSLOW. CMS VARIABLE/FIXED and the secondary header overlay are not implemented. |
| 🟡 <a id="s-fileupdate"></a>FILEUPDATE | Must not be first. Each input record is at least 11 bytes: columns 1-10 are the record number, the rest is the replacement. Copies through when an output is connected. | Host path only. Also DISKUPDATE. A different-length replacement keeps later records (CMS V-format would truncate). CMS FIXED blocked updates are not implemented. |

### Selecting records, with limits

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-locate"></a>LOCATE | Keeps records that contain a string (or any character, with ANYOF). | `$field` is an input range (same missing/non-object rules as SPEC). MIXED, ONES, ZEROS, and IBM column ranges are not supported yet. |
| 🟡 <a id="s-nlocate"></a>NLOCATE | The converse of LOCATE. | Same limits as LOCATE. Also NOTLOCATE. |
| 🟡 <a id="s-take"></a>TAKE | Keeps the first or last *n* records. | Byte counts are not supported yet. |
| 🟡 <a id="s-drop"></a>DROP | Discards the first or last *n* records. | Byte counts are not supported yet. DROP is not another name for HOLE. |
| 🟡 <a id="s-tolabel"></a>TOLABEL | Copies through the record before the first prefix match. | A live CALLPIPE caller can read the matching record again, including a Regina helper CALLPIPE that names STEM or VAR. |
| 🟡 <a id="s-whilelabel"></a>WHILELABEL | Copies while records begin with the string. | Same leftover-record limit as TOLABEL. |
| 🟡 <a id="s-strtolabel"></a>STRTOLABEL | TOLABEL with a delimited string. | Same leftover-record limit as TOLABEL. |
| 🟡 <a id="s-strwhilelabel"></a>STRWHILELABEL | WHILELABEL with a delimited string. | Same leftover-record limit as TOLABEL. |
| 🟡 <a id="s-zone"></a>ZONE | Runs another stage on a column subset and writes the original record. | Buffers until the end of the file instead of streaming one record at a time. Some end-of-file behaviour of the nested stage is not matched yet. |

### Changing and reshaping records, with limits

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-change"></a>CHANGE | Replaces text in each record. | `$field` is an input range (a replacement stores a JSON string). IBM column ranges are not supported yet. |
| 🟡 <a id="s-spec"></a>SPEC | Builds output records from fields, words, literals, and placements. | Field identifiers (`a:1`), counters `#0` to `#9`, IF/THEN/ELSE/ENDIF, SET (`:=` / `+=`), PRINT, PICTURE (a run of `9` digits), and NOWRITE work. SELECT, ELSEIF, TODCLOCK, packed/float/date conversions, extra output streams, and full COBOL pictures are not supported yet. Portable conversions C2X, X2C, C2B, B2C, X2B, and B2X work. Also SPECS. |

### Sorting and counting, with limits

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-sort"></a>SORT | Sorts records. Default is ascending, whole record. | `$field` keys work (binary on SPEC display text). IBM column ranges and PAD / NOPAD are not supported yet. UNIQUE and COUNT work. |

### Encoding, with limits

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-xlate"></a>XLATE | Translates characters, including upper/lower case and from-to pairs. | Also TRANSLATE. Code-page numbers, A2E / E2A, and live CMS input/output tables are not supported yet. Case tables are ASCII. |
| 🟡 <a id="s-crc"></a>CRC | Writes a 16-bit CRC16I checksum of the concatenated input (record boundaries do not matter) as two big-endian bytes. APPEND copies the input and then writes the checksum. A secondary output receives the checksum while the primary copies the input. | Polynomial 0x8005, initial 0x8000, output XOR 0x0000, MSB-first. This has not been checked against an IBM CRC16I result. |
| 🟡 <a id="s-deblock"></a>DEBLOCK | Splits a byte stream into records. | FIXED *n* (also a bare number, and bare DEBLOCK as FIXED 80) plus LINEND and CRLF. FIXED concatenates input records and then splits every *n* characters; a leftover shorter group is written last. Other IBM record formats (STRING, C, CMS, V/VB, and the rest) are not supported. |

### Running commands and nested pipelines

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-command"></a>COMMAND | Runs a host process and writes its output as records. | Also CMD. This is a portable process runner, not a CMS command. There is no secondary stream for the return code. |
| 🟡 <a id="s-pipcmd"></a>PIPCMD | Reads command records and issues them into the running pipeline. | ADDSTREAM, EOFREPORT, ISSUEMSG, SETRC, and the REXX command are honoured (same code as ADDRESS PIPELINE). CALLPIPE streams. ADDPIPE adds to the running set (insert-between). STREAMSTATE ALL is REXX-only and is rejected. |
| 🟡 <a id="s-pipestop"></a>PIPESTOP | When a record arrives, wakes stages that are waiting on a timer, then copies the record through. | The CMS-only stop signal is not implemented. DELAY and BEAT are the stages that wake. |
| 🟡 <a id="s-runpipe"></a>RUNPIPE | Runs each input record as a new pipeline and intercepts messages. | Event traces, pause-on-message, and CMS message-level bits are not implemented yet. |
| 🟡 <a id="s-subcom"></a>SUBCOM | Issues each command to a named subcommand environment. | `COMMAND`, `CMD`, `SYSTEM`, `SH`, and `SHELL` run the host shell (the same runner as COMMAND). CMS, TSO, and other named environments are not implemented. Use PIPCMD for pipeline commands. |
| 🟡 <a id="s-stack"></a>STACK | A process-wide FIFO or LIFO program stack. When first, drains the stack. When not first, pushes records and copies them through if an output is connected. Default is LIFO. | In-process deque for the life of this `pipe` process, not the CMS console stack. Use CALLPIPE from a REXX program to stack in one nested pipeline and read in a later one. |
| 🟡 <a id="s-sysvar"></a>SYSVAR | Must be first. With no operands, writes one `NAME value` record per environment variable, sorted by name. Named operands write one value each. | Host environment plus computed `OS`, `ARCH`, `PID`, `CWD`, `HOSTNAME`, `USER`, `HOME`, `PATH`, and `TEMP`. CMS system variables are not implemented. |

### Dates and times

| Stage | What it does | Limits |
|---|---|---|
| 🟡 <a id="s-dateconvert"></a>DATECONVERT | Converts the first word of each record between portable date formats: `ISO` (`YYYY-MM-DD`), `YMD` / `ORDERED`, `DMY` / `EUROPEAN`, `MDY` / `USA`, `JULIAN` (`YYYYDDD`), and `GREG` (`yyyymmddhhmmss` at midnight). Default FROM and TO are ISO. | This is not the IBM DATE stage. IBM date keywords beyond this set are not implemented. Invalid dates go to the secondary output when it is connected. |
| 🟡 <a id="s-greg2sec"></a>GREG2SEC | Converts a Gregorian timestamp (`yyyymmddhhmmss`, or `yyyy-mm-dd hh:mm:ss` / `T`) to whole seconds since 1970-01-01 00:00:00 UTC. | UTC Unix time, not a CMS timezone or TODCLOCK. Invalid values go to the secondary output when it is connected. |
| 🟡 <a id="s-sec2greg"></a>SEC2GREG | The converse of GREG2SEC: whole seconds to `yyyymmddhhmmss` UTC. | Same UTC limit as GREG2SEC. Years outside 0000 through 9999 are rejected. |
| 🟡 <a id="s-timestamp"></a>TIMESTAMP | Prefixes each record with a UTC stamp `YYYY-MM-DD HH:MM:SS` and a separator (default one blank). An optional delimited string replaces the separator. | UTC, not local time. |

---

<a id="writing-your-own"></a>
## ✍️ Writing your own stages

A user-written stage is a program you write that reads records from its input and writes records to its output, used by naming the file in the pipeline.

REXX and Python are the two languages supported today. They fill the same role: a filter you own, sitting in the specification the same way a built-in stage does.

<a id="rexx-stages"></a>
### REXX stages

Write a `.rexx` or `.rex` program that uses pipeline commands. Put the file path in the specification, or write `REXX` and then the path:

```text
pipe "literal hello | examples/upper.rexx | console"
```

A typical filter reads one record, writes one record, and stops at end of file:

```rexx
/* upper.rexx */
DO FOREVER
  'READTO LINE'
  IF RC = 12 THEN LEAVE
  'OUTPUT' TRANSLATE(LINE)
END
```

When Regina is installed, the program runs on Regina with the PIPELINE environment in a helper process (the same `pipe` binary, relaunched with a hidden flag). READTO, PEEKTO, OUTPUT, SHORT, SELECT, COMMIT, SEVER, and CALLPIPE go through the dispatcher one record at a time, including CALLPIPE that names STEM, VAR, or another variable-pool stage. When Regina is not installed, a small built-in interpreter still runs the common pipeline commands. CMS not-equal operators `/=` and `^=` are rewritten to `\=` outside strings and comments so Regina on Linux accepts old CMS source. Set `PIPE_REGINA_INPROC=1` to force the old in-process drain path.

<a id="rexx-commands"></a>
**REXX pipeline commands today**

Complete (✅):

- READTO reads or discards one input record into a variable.
- PEEKTO waits for the next input record without consuming it. After PEEKTO, CALLPIPE `*:` / `*.input:` sees that unread record. A nested pipeline that does not consume the rest (TOLABEL) leaves those records for the caller.
- OUTPUT writes a line.
- SHORT connects or severs the selected input and output.
- SELECT chooses a stream: `INPUT`, `OUTPUT`, `BOTH`, a bare number (both sides), `ANYINPUT`, PRIMARY / SECONDARY / TERTIARY, or a name defined on this stage (ADDSTREAM). Unknown is RC 4.
- COMMIT commits to a new level (subset interpreter and Regina).
- ADDSTREAM creates a stream identifier. A number selects that number. A new name is bound to the next unused number. The return code is the stream number. A duplicate name or PRIMARY / SECONDARY / TERTIARY is RC -178.
- EOFREPORT CURRENT / ANY / ALL makes a later SHORT/SEVER report as RC 8 from PEEKTO, READTO, or OUTPUT instead of RC 12.
- GETRANGE extracts an `inputRange` (from SCANRANGE, or an inline range) into a variable. RC 8 when the starting column, word, or field is missing.
- SCANRANGE parses an `inputRange` from the start of a string. SCANSTRING parses a `delimitedString`.
- ISSUEMSG writes `number [component] [tokens]` as a pipeline message. There is no IBM FPL message repository; this is a portable stand-in.
- MESSAGE writes a message (stderr, or the RUNPIPE sink).
- MAXSTREAM, STAGENUM, STREAMNUM, and STREAMSTATE match the PIPCMD implementations. STREAMNUM accepts a number, `*`, PRIMARY / SECONDARY / TERTIARY, or a name on this stage. STREAMSTATE ALL sets a stem (`name.0` count, `name.1` …).
- RESOLVE returns 1 when the name is a registered built-in, 0 when it is not.
- REXX *path* [*args*] runs that REXX filter on the selected streams (CALLPIPE `*: | path | *:`). Nested Regina is not re-entered; an inner `.rexx` uses the subset interpreter.
- SETRC sets the stage return code. A nonzero EXIT still wins; EXIT 0 keeps SETRC.
- SEVER INPUT / OUTPUT breaks that connection. SUSPEND yields so other stages can run (a no-op while Regina is in the helper: the parent waits on the next protocol frame).
- ADDPIPE adds a specification to the running set. It does not wait and does not restore. Connectors insert the nested pipeline on the path so the caller keeps reading and writing. See [ADDPIPE topology](design/addpipe-topology.md).

Present, with limits (🟡):

- CALLPIPE runs a subroutine pipeline. Live callers (subset REXX, PIPCMD, built-ins such as PREFACE, and a Regina helper) loan their streams so records flow one at a time. Connectors include `*:`, `*.input.n:`, `*.output.n:`, PRIMARY / SECONDARY / TERTIARY, and a name defined on the caller (`*.input.FOO:`). STEM, VAR, and the other variable-pool stages use reverse SHV so they stay on that live path. A nested SELECT FOO does not see the caller's FOO. See [named stream identifiers](design/named-stream-identifiers.md).
- BEGOUTPUT is accepted. In the subset interpreter, SAY then writes to the selected output. Regina SAY still goes to the terminal; use OUTPUT.
- NOCOMMIT is accepted and recorded. The dispatcher still auto-commits to level 0 before the stage body, so it cannot un-commit that.

Sharing REXX variables with the pipeline is done with built-in stages (STEM, VAR, VARSET, VARFETCH, REXXVARS, VARLOAD, VARDROP), not extra REXX commands. They need Regina and CALLPIPE. See [REXX variable pool](#s-stem).

<a id="python-stages"></a>
### Python stages

Write a `.py` program that reads records from its input and writes records to its output. Put the file path in the specification, the same way you name a REXX program:

```text
pipe "literal hello | examples/upper.py | console"
```

```python
import pipelines as p

for rec in p.records():
    p.output(rec.upper())
```

Each Python stage runs as its own Python 3.10 or later process. You can mix REXX and Python stages in one pipeline. The helper module offers `readto`, `peekto`, `output`, `short`, `records()`, and `exit`.

<a id="python-multistream"></a>
Python stages are single-stream for now: one input and one output. Selecting extra streams, running a nested pipeline from Python, and related calls are 📅 still to come.

---

<a id="planned"></a>
## 📅 Planned

These items are coming, and nothing in this section is available to run today.

<a id="streaming-callpipe"></a>
Streaming CALLPIPE is documented under [REXX pipeline commands](#rexx-commands). Named stream identifiers are documented under [FANOUT](#s-fanout), [FANIN](#s-fanin), those same commands, and [docs/design/named-stream-identifiers.md](design/named-stream-identifiers.md).

**Multi-stream Python stages.** Python filters today have one input and one output. Selecting extra streams and running a nested pipeline from Python are planned. See [Python stages](#python-stages).

Deeper SPEC work (SELECT, extra conversions, extra output streams, and full pictures) is part of finishing SPEC, not a new stage. It is noted under [🟡 Works, with limits](#works-with-limits).

---

<a id="not-planned"></a>
## ⛔ Not planned

These families need CMS, z/VM, MVS, a 3270, a tape drive, or another mainframe facility, and this port will not implement them or invent a look-alike under the same name.

File stages you *can* use (`DISK`, `<`, `>`, `>>`) take host paths instead of CMS `fn ft fm`.

| Family | Why it stays out |
|---|---|
| <a id="f-cms-minidisk-and-sfs"></a>⛔ CMS minidisk and SFS | Those drivers address CMS disks and the Shared File System. This port reads and writes host paths. |
| <a id="f-mvs-datasets-and-pds"></a>⛔ MVS datasets and PDS | Those drivers address z/OS datasets, PDS members, and SYSOUT. |
| <a id="f-openextensions-hfs"></a>⛔ OpenExtensions / HFS | Those drivers address z/OS UNIX files and descriptors. BFS, BFSDIRECTORY, BFSQUERY, BFSREPLACE, BFSSTATE, and BFSXECUTE stay here. |
| <a id="f-3270-and-fullscreen"></a>⛔ 3270 and fullscreen | Those programs drive a 3270 screen. There is no fullscreen terminal here. 3270BFRA, 3270ENC, and FULLSCREEN stay here. |
| <a id="f-tape-and-unit-record"></a>⛔ Tape and unit record | Tape, punch, reader, and printer devices are not present on this host. |
| <a id="f-track-and-ckd"></a>⛔ Track and CKD | Those programs speak mainframe disk geometry and related record formats. |
| <a id="f-cp-cms-and-tso-command-stages"></a>⛔ CP, CMS, and TSO command stages | Full CP, CMS, and TSO command fidelity is a mainframe host, not this process runner. |
| <a id="f-cp-services"></a>⛔ CP services | Messages, device info, and related CP queries need z/VM. STARMONITOR stays here. |
| <a id="f-tcp-udp-and-the-resolver"></a>⛔ TCP / UDP and the resolver | Network and hostname stages are not in this port. |
| <a id="f-sql-db2"></a>⛔ SQL / DB2 | Those stages talk to a mainframe database. |
| <a id="f-ispf-xedit-and-hlasm"></a>⛔ ISPF, XEDIT, and HLASM | Those stages need ISPF, XEDIT, or the assembler. |
| <a id="f-iucv-vmcf-and-storage-peek"></a>⛔ IUCV, VMCF, and storage peek | Those stages reach VM interconnects and guest storage. INSTORE and OUTSTORE are implemented as an in-process buffer. |
| <a id="f-dfsort-iebcopy-and-maclib"></a>⛔ DFSORT, IEBCOPY, and maclib | Those stages wrap mainframe utilities and libraries. |
| <a id="f-file-status-loader-tables-and-service-commands"></a>⛔ File-status, loader tables, and service commands | STATE, HELP, QUERY, AHELP, and similar programs are CMS or z/OS services. |
| <a id="f-ebcdic-transforms"></a>⛔ EBCDIC transforms | This port works in host bytes. APL encode/decode, ASA carriage, overstrike, 3270 graphics, and CMS cipher assists stay with an EBCDIC host. DIGEST (SHA and MD5) is the exception; it is implemented in software. |
| <a id="f-niche-mainframe-record-formats"></a>⛔ Niche mainframe record formats | ADDRDW, PACK, UNPACK, BLOCK, FBLOCK, and a few similar programs format CMS or OS records that this host does not use. |

---

<a id="additional-stages"></a>
<a id="experimental-extensions"></a>
## Additional stages

A record may be one JSON object, so you can name a field instead of a column. Array fields use `$books.0` paths, `JSON SPLIT`, and `JSON ARRAY`. Consecutive objects that are not a top-level array use `JSON OBJECTS`. User-facing reference: [json-and-fields.md](json-and-fields.md). Design notes: [json-rows.md](design/json-rows.md).

| Stage | What it does | Notes |
|---|---|---|
| <a id="s-json"></a>JSON | `ADD $total = expr`, `SET`, `DELETE`, `KEEP`, `GET`, `SPLIT $books [KEEP]`, `COLLECT $books`, `ARRAY`, `OBJECTS`. Arithmetic on numeric fields (`$qty * $amount`), string `+` / `||` concat. | Input must be one JSON object except `ARRAY`, which expands a top-level JSON array, and `OBJECTS`, which splits consecutive JSON objects. Non-object input is a clear error. |
| <a id="s-csv"></a>CSV | Reader: header row first, one JSON object per later row. `STRINGS` keeps every field as a string. `WRITE` turns JSON objects back into CSV. | RFC 4180 quoting. Number rule: optional sign, `0` or `[1-9][0-9]*`, optional fraction, optional exponent. `007` stays a string. |
| <a id="s-http"></a>HTTP | `GET`/`POST`/`PUT`/`PATCH`/`DELETE`/`HEAD` plus a url, `JSON`, `INTO $field`, `ENVELOPE`, `LINES`, `HEADER`/`BEARER ENV`, `OK`, `TIMEOUT`, `RETRY`, `PARALLEL`, `LIMIT`. `DELETE` needs `WRITE`. | One request as the first stage, or one per input record. Primary: OK replies. Secondary: failures. Secrets from environment variables. Credential headers are not forwarded across origins on a redirect. User page: [outside-world.md](outside-world.md). |
| <a id="s-untag"></a>UNTAG | `[BLANK]`. Removes HTML and XML tags from each record and writes the text that remains. | Comments and the content of `script` and `style` are dropped. Tags can span records. `BLANK` writes a space for each tag. User page: [html-text.md](html-text.md). |
| <a id="s-htmldecode"></a>HTMLDECODE | `[BLANK]`. Converts HTML character references to characters. | Named HTML5 references, decimal `&#160;`, hex `&#xA0;`. Unknown or malformed references stay as they are. `&nbsp;` is a non-breaking space; `BLANK` writes a space. User page: [html-text.md](html-text.md). |
| <a id="s-htmlencode"></a>HTMLENCODE | Writes `&`, `<`, `>`, quotes, and apostrophes as `&amp;`, `&lt;`, `&gt;`, `&quot;`, and `&apos;`. | Other bytes, including UTF-8 text, are copied as they are. User page: [html-text.md](html-text.md). |
| <a id="s-htmltable"></a>HTMLTABLE | `[number \| ALL] [CONTAINING dstring] [SEPARATOR xorc \| TAB] [CSV] [NOHEADER] [REFERENCES]`. Reads HTML and writes one record per table row. | Default is the first table and a tab between cells. Header rows stay unless `NOHEADER`. Footnote `sup.reference` is dropped unless `REFERENCES`. Nested tables are counted separately. User page: [html-text.md](html-text.md). |
| <a id="s-parquet"></a>PARQUET | Reader: `parquet path [$column ...]`. Writer: `parquet write path` plus optional SNAPPY, ZSTD, GZIP, LZ4, or UNCOMPRESSED. | Reader must be first. A folder is every `*.parquet` part file, in sorted path order; Spark housekeeping is skipped, and Hive folders such as `region=East` fill `$region`. WRITE must not be first; it copies records through when its output is connected. SNAPPY is the default. Schema comes from the first non-null of each field. Integer and float in one field become float until the first row group is written. User page: [json-and-fields.md](json-and-fields.md). |
| <a id="s-arrow"></a>ARROW | Reader: `arrow path [$column ...]`. Writer: `arrow write path` plus optional LZ4, ZSTD, UNCOMPRESSED, and STREAM. | Reader must be first. Auto-detects IPC file (`.arrow`, Feather v2 `.feather`) and IPC stream (`.arrows`). A folder is every `*.arrow`, `*.feather`, and `*.ipc` file, in sorted path order; housekeeping is skipped, and Hive folders such as `region=East` fill `$region`. WRITE must not be first; it copies records through when its output is connected. Uncompressed IPC file format is the default. Schema comes from the first non-null of each field. Integer and float in one field become float until the first batch is written. User page: [json-and-fields.md](json-and-fields.md). |
| <a id="s-sqlite"></a>SQLITE | Reader: `sqlite path table` or `sqlite path /SELECT .../`. Writer: `sqlite write path table` plus optional APPEND or REPLACE. | Reader must be first and opens the file read-only, so a missing path does not create a `.db` file. A bare table name reads every row; a delimited string is SQL. WRITE must not be first; it copies records through when its output is connected. APPEND is the default; REPLACE drops and recreates the table. Schema comes from the first object's keys. Integer and float in one field become REAL. Booleans become INTEGER 0 or 1. Nested arrays and objects become TEXT. User page: [json-and-fields.md](json-and-fields.md). |
| <a id="s-excel"></a>EXCEL | Reader: `excel path` plus optional SHEET, RANGE, and NOHEADERS. Writer: `excel write path` plus optional SHEET. | Reader must be first. SHEET is an exact worksheet name or a 1-based index; the first sheet is the default. RANGE is an A1 cell range. The first row of the sheet or range is the header unless NOHEADERS, which names columns `col1`, `col2`, and so on. Blank header cells become `colN`; duplicate headers keep the first name and suffix later ones `_2`, `_3`, and so on. Reads `.xlsx`, `.xls`, `.xlsb`, and `.ods`. WRITE must not be first; it copies records through when its output is connected and writes `.xlsx`. Sheet1 is the default sheet name. Column order is first-seen field order across incoming records. Nested objects and arrays become compact JSON strings. Empty cells and JSON null become blank. Excel error cells such as `#DIV/0!` become that string. User page: [json-and-fields.md](json-and-fields.md). |
| <a id="s-gsheets"></a>GSHEETS | Reader: `gsheets url-or-id` plus optional SHEET, RANGE, NOHEADERS, TOKEN ENV, and KEYFILE. Writer: `gsheets write url-or-id` plus optional SHEET, RANGE, APPEND or REPLACE, TOKEN ENV, and KEYFILE. | Reader must be first. A public sheet (Anyone with the link can view) needs no credentials. TOKEN ENV or KEYFILE (or `GOOGLE_SHEETS_TOKEN` / `GOOGLE_APPLICATION_CREDENTIALS`) is required for a private sheet and for WRITE. Credentials go to Google or `PIPE_GSHEETS_API_BASE`, not to a host taken from the URL. REPLACE is the default on WRITE; APPEND adds rows. WRITE must not be first; it copies records through when its output is connected. Header handling matches EXCEL. Writes use RAW input so strings stay strings. User page: [json-and-fields.md](json-and-fields.md). |
| <a id="s-llm"></a>LLM | `llm provider:model /prompt/` plus optional JSON, INTO $field, SYSTEM, KEY ENV or TOKEN ENV, ENDPOINT, TIMEOUT, RETRY, PARALLEL, LIMIT. Providers: `openai:<model>`, `azure:<deployment>`, `ollama:<model>`, `openrouter:<model>`. | One call as the first stage, or one per input record. First-stage `json` writes one record per object in `{"records":[...]}` (or a bare array, or a single object). Primary: replies. Secondary: failures. Secrets from environment variables. `ENDPOINT` does not send the provider's default key. Default LIMIT 1000; paid-for replies are written in order, then a further call fails. Opening a graph does not call a model. User page: [outside-world.md](outside-world.md). |

Stages such as SPEC, PICK, SORT, LOCATE, NLOCATE, CHANGE, COLLATE, and LOOKUP can use a `$field` such as `$qty`, or a path into nested objects and arrays, such as `$a.b` and `$books.0.title`. COLLATE and LOOKUP can still use column ranges. The rules for field paths, missing fields, and expressions are in [json-and-fields.md](json-and-fields.md).

```text
pipe "< examples/orders.csv | csv | json add $total = $qty * $amount | pick $total > /100/ | spec $customer 1 / spent / next $total next | console"
```

writes `Ann spent 360` and `Cam spent 400`. On Linux and macOS, swap the double quotes around the specification for single quotes.

<a id="ideas"></a>
## 💡 Ideas for future stages

This section is a wish list of extensions beyond the IBM catalog: ideas and suggestions, not commitments, not a schedule, and not a plan. They are described by what they do, and they would not be given invented IBM-looking names.

Many of these can already be approximated today with a ✍️ Python stage: a small `.py` program that reads records and writes records. If you want to try one now, that is the way. Suggestions are welcome. Open an issue, or mention an idea on a pull request.

### Data formats

- **CSV with proper quoting.** `CSV` / `CSV WRITE` are in [Additional stages](#additional-stages). Still open: a stream reader that rebuilds rows without relying on `<` line records, and richer header options.
- **JSON and JSON Lines.** `JSON` plus `$qty` / `$books.0` in SPEC, PICK, SORT, LOCATE, NLOCATE, CHANGE, COLLATE, and LOOKUP, `JSON SPLIT`, `JSON COLLECT`, `JSON ARRAY`, and `JSON OBJECTS` are in [Additional stages](#additional-stages). Still open: a JSON Lines file driver.
- **XML and YAML.** Pull fields out of XML or YAML, and write records back in those formats.
- **TOML.** The same idea for TOML config files, which show up often next to JSON and YAML.
- **Parquet and Arrow.** `PARQUET` and `ARROW` read and write JSON object records; they are in [Additional stages](#additional-stages). Still open: an explicit schema operand.
- **Compressed archives.** Read and write gzip, zip, and tar so a pipeline can consume or produce compressed data without a separate COMMAND.

### Databases

- **SQLite.** `SQLITE` and `SQLITE WRITE` read and write JSON object records; they are in [Additional stages](#additional-stages). Still open: attaching to a running server, or an explicit schema operand.
- **PostgreSQL.** The same idea against a network Postgres database.
- **ODBC.** A general way to talk to databases the host already has a driver for.
- **SQL over files.** Run a SQL query over CSV or Parquet files that sit on disk (the kind of work DuckDB does well).

### Documents

- **Excel workbooks.** `EXCEL` and `EXCEL WRITE` read and write JSON object records; they are in [Additional stages](#additional-stages). Still open: writing `.xls` / `.ods`, or appending to an existing workbook.
- **PDF text extraction.** Pull text out of a PDF into records.
- **HTML tables.** `HTMLTABLE` reads a table into records; `UNTAG`, `HTMLDECODE`, and `HTMLENCODE` are in [Additional stages](#additional-stages). Still open: write records as a simple HTML table.

### Network and cloud

- **HTTP and REST.** `HTTP` is in [Additional stages](#additional-stages). Still open: streaming request bodies and cloud sign-in on the same stage.
- **Language models.** `LLM` is in [Additional stages](#additional-stages). Still open: caching replies, streaming tokens, or more providers on the same stage.
- **Google Sheets.** `GSHEETS` and `GSHEETS WRITE` read and write JSON object records; they are in [Additional stages](#additional-stages). Still open: batching very large writes, or a drive-folder listing stage.
- **Cloud object storage.** Read and write objects in S3 or Azure Blob Storage.
- **Clipboard.** Read the host clipboard as records, or write records onto it.

### Text processing

- **Regular-expression selection.** Keep or change records using a modern regular expression, which LOCATE and CHANGE do not offer.
- **Unicode case and normalization.** Fold case and normalize Unicode beyond the ASCII tables in XLATE.
- **Whole-file distinct.** Drop duplicate records wherever they occur, not only when they sit next to each other (UNIQUE today is adjacent).
- **Templates.** Fill a template from fields in each record (the kind of work people do with mustache or format strings).
- **Directory listings.** Write host paths, sizes, and timestamps as records, so a pipeline can pick which files to read.
- **Diff of two streams.** Compare two inputs and write the added, removed, and changed records.

---

## Trademarks

CMS Pipelines and z/VM are trademarks of IBM. This project is not affiliated with or endorsed by IBM.
