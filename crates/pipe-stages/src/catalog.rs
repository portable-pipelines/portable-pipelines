//! Stage catalog for the GUI: palette group, stream counts, syntax, help, and
//! default stream labels.
//!
//! Inspection data only. Nothing here changes how a stage runs.

use crate::registry::StageRegistry;
use crate::topology::is_language_stage_verb;

/// Palette group for a built-in (and, later, user) stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteGroup {
    DeviceDrivers,
    Selection,
    FiltersAndReformatting,
    Multistream,
    MyRexxAndPython,
    MyPipes,
}

impl PaletteGroup {
    /// Left-to-right order of the six palette headings.
    pub const ALL: [Self; 6] = [
        Self::DeviceDrivers,
        Self::Selection,
        Self::FiltersAndReformatting,
        Self::Multistream,
        Self::MyRexxAndPython,
        Self::MyPipes,
    ];

    /// Heading used in the stage palette (Release 3) and Properties.
    pub fn label(self) -> &'static str {
        match self {
            Self::DeviceDrivers => "Device drivers",
            Self::Selection => "Selection",
            Self::FiltersAndReformatting => "Filters and reformatting",
            Self::Multistream => "Multistream",
            Self::MyRexxAndPython => "My REXX and Python stages",
            Self::MyPipes => "My pipes",
        }
    }

    pub fn is_user_bucket(self) -> bool {
        matches!(self, Self::MyRexxAndPython | Self::MyPipes)
    }
}

/// Inclusive stream count. `max` is `None` when the stage accepts any number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamBounds {
    pub min: u32,
    pub max: Option<u32>,
}

/// One built-in stage, including documented synonyms as their own rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageCatalogEntry {
    pub name: &'static str,
    pub group: PaletteGroup,
    pub inputs: StreamBounds,
    pub outputs: StreamBounds,
    pub syntax: &'static str,
    pub help: &'static str,
    pub input_labels: &'static [(u32, &'static str)],
    pub output_labels: &'static [(u32, &'static str)],
}

const NONE: &[(u32, &str)] = &[];
const MATCHED: &[(u32, &str)] = &[(0, "matched"), (1, "unmatched")];
const UNMATCHED_FIRST: &[(u32, &str)] = &[(0, "unmatched"), (1, "matched")];
const TAKEN: &[(u32, &str)] = &[(0, "taken"), (1, "rest")];
const DROPPED: &[(u32, &str)] = &[(0, "dropped"), (1, "rest")];
const IN_RANGE: &[(u32, &str)] = &[(0, "inside"), (1, "outside")];
const TRUE_FALSE: &[(u32, &str)] = &[(0, "true"), (1, "false")];
const DATA_CTRL: &[(u32, &str)] = &[(0, "data"), (1, "control")];
const BODY_PREFACE: &[(u32, &str)] = &[(0, "body"), (1, "preface")];
const BODY_APPEND: &[(u32, &str)] = &[(0, "body"), (1, "appendix")];
const LOOKUP_IN: &[(u32, &str)] = &[(0, "input"), (1, "table")];
const LOOKUP_OUT: &[(u32, &str)] = &[(0, "found"), (1, "not found"), (2, "extra")];
const MASTER_UPD: &[(u32, &str)] = &[(0, "master"), (1, "log")];
const FOUND_MISS: &[(u32, &str)] = &[(0, "ok"), (1, "other")];
#[cfg(feature = "http")]
const HTTP_OUT: &[(u32, &str)] = &[(0, "ok"), (1, "failed")];
#[cfg(feature = "llm")]
const LLM_OUT: &[(u32, &str)] = &[(0, "ok"), (1, "failed")];
const THREE_OUT: &[(u32, &str)] = &[(0, "first"), (1, "second"), (2, "third")];
const TABLE_IN: &[(u32, &str)] = &[(0, "primary"), (1, "other")];

const fn bounds(min: u32, max: Option<u32>) -> StreamBounds {
    StreamBounds { min, max }
}

const fn entry(
    name: &'static str,
    group: PaletteGroup,
    in_min: u32,
    in_max: Option<u32>,
    out_min: u32,
    out_max: Option<u32>,
    syntax: &'static str,
    help: &'static str,
    input_labels: &'static [(u32, &'static str)],
    output_labels: &'static [(u32, &'static str)],
) -> StageCatalogEntry {
    StageCatalogEntry {
        name,
        group,
        inputs: bounds(in_min, in_max),
        outputs: bounds(out_min, out_max),
        syntax,
        help,
        input_labels,
        output_labels,
    }
}

const CATALOG: &[StageCatalogEntry] = &[
    entry(
        "LITERAL",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "LITERAL [record]",
        "Writes one record: the rest of the clause after the verb.",
        NONE,
        NONE,
    ),
    entry(
        "CONSOLE",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "CONSOLE [EOF delimited-string | NOEOF]",
        "Writes records to Console and messages. As the first stage, reads lines instead.",
        NONE,
        NONE,
    ),
    entry(
        "TERMINAL",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "TERMINAL [EOF delimited-string | NOEOF]",
        "Same as CONSOLE: write to Console and messages, or read when first.",
        NONE,
        NONE,
    ),
    entry(
        "DISK",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "DISK path",
        "Reads a host file when first; later, appends or creates that file.",
        NONE,
        NONE,
    ),
    entry(
        "<",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "< path",
        "Reads records from a host file.",
        NONE,
        NONE,
    ),
    entry(
        ">",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        "> path",
        "Replaces a host file with the records it reads.",
        NONE,
        NONE,
    ),
    entry(
        ">>",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        ">> path",
        "Appends the records it reads to a host file.",
        NONE,
        NONE,
    ),
    entry(
        "FILEBACK",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "FILEBACK path",
        "Reads a host file last record first.",
        NONE,
        NONE,
    ),
    entry(
        "DISKBACK",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "DISKBACK path",
        "Same as FILEBACK: read a host file last record first.",
        NONE,
        NONE,
    ),
    entry(
        "FILERAND",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "FILERAND path [range…]",
        "Reads or writes selected records of a host file by number.",
        NONE,
        NONE,
    ),
    entry(
        "DISKRAND",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "DISKRAND path [range…]",
        "Same as FILERAND: selected records of a host file by number.",
        NONE,
        NONE,
    ),
    entry(
        "FILEFAST",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "FILEFAST path",
        "Reads a host file when first; later, appends or creates that file.",
        NONE,
        NONE,
    ),
    entry(
        "DISKFAST",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "DISKFAST path",
        "Same as FILEFAST: read a host file when first, or write later.",
        NONE,
        NONE,
    ),
    entry(
        "FILESLOW",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "FILESLOW path [FROM n]",
        "Like FILEFAST, with an optional starting record number.",
        NONE,
        NONE,
    ),
    entry(
        "DISKSLOW",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "DISKSLOW path [FROM n]",
        "Same as FILESLOW: file I/O with an optional starting record number.",
        NONE,
        NONE,
    ),
    entry(
        "FILEUPDATE",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        1,
        Some(1),
        "FILEUPDATE path",
        "Updates records in a host file in place.",
        NONE,
        NONE,
    ),
    entry(
        "DISKUPDATE",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        1,
        Some(1),
        "DISKUPDATE path",
        "Same as FILEUPDATE: update records in a host file in place.",
        NONE,
        NONE,
    ),
    entry(
        "CRC",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        1,
        Some(2),
        "CRC [APPEND]",
        "Writes a 16-bit checksum of the concatenated input.",
        NONE,
        NONE,
    ),
    entry(
        "INSTORE",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "INSTORE",
        "Holds records in memory and plays them back.",
        NONE,
        NONE,
    ),
    entry(
        "OUTSTORE",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        "OUTSTORE",
        "Stores the records it reads in memory.",
        NONE,
        NONE,
    ),
    entry(
        "COMMAND",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        1,
        Some(1),
        "COMMAND host-command",
        "Runs a host process and writes its output as records.",
        NONE,
        NONE,
    ),
    entry(
        "CMD",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        1,
        Some(1),
        "CMD host-command",
        "Same as COMMAND: run a host process and write its output.",
        NONE,
        NONE,
    ),
    entry(
        "LOCATE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "LOCATE [ANYCASE] [ANYOF] [delimited-string]",
        "Keeps records that contain the search string; others leave on output 1.",
        NONE,
        MATCHED,
    ),
    entry(
        "NLOCATE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NLOCATE [ANYCASE] [ANYOF] [delimited-string]",
        "Keeps records that do not contain the search string; matches leave on output 1.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "NOTLOCATE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NOTLOCATE [ANYCASE] [ANYOF] [delimited-string]",
        "Same as NLOCATE: keep records that do not contain the search string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "TAKE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "TAKE [FIRST|LAST] [n|*]",
        "Takes the first or last n records; the rest leave on output 1.",
        NONE,
        TAKEN,
    ),
    entry(
        "DROP",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "DROP [FIRST|LAST] [n|*]",
        "Drops the first or last n records; those leave on output 0 and the rest on output 1.",
        NONE,
        DROPPED,
    ),
    entry(
        "STRIP",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "STRIP [LEADING|TRAILING|BOTH] [delimited-string]",
        "Removes leading and/or trailing characters from each record.",
        NONE,
        NONE,
    ),
    entry(
        "CHANGE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "CHANGE [ANYCASE] /old/new/ [n|*]",
        "Replaces occurrences of one string with another in each record.",
        NONE,
        NONE,
    ),
    entry(
        "COUNT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "COUNT CHARACTERS|WORDS|LINES|MINLINE|MAXLINE…",
        "Counts characters, words, or records (and optional min/max length).",
        NONE,
        NONE,
    ),
    entry(
        "SORT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SORT [key…]",
        "Reads all records, sorts them, then writes them.",
        NONE,
        NONE,
    ),
    entry(
        "BUFFER",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "BUFFER",
        "Reads all records, then writes them.",
        NONE,
        NONE,
    ),
    entry(
        "FANOUT",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        None,
        "FANOUT",
        "Copies each record to every connected output stream.",
        NONE,
        NONE,
    ),
    entry(
        "FANIN",
        PaletteGroup::Multistream,
        1,
        None,
        1,
        Some(1),
        "FANIN",
        "Reads input streams in order and writes them to one output.",
        NONE,
        NONE,
    ),
    entry(
        "FANINANY",
        PaletteGroup::Multistream,
        1,
        None,
        1,
        Some(1),
        "FANINANY",
        "Reads whichever input stream has a record ready.",
        NONE,
        NONE,
    ),
    entry(
        "FANINTWO",
        PaletteGroup::Multistream,
        2,
        Some(2),
        1,
        Some(1),
        "FANINTWO",
        "Merges two inputs, giving the second input priority.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "FANOUTWO",
        PaletteGroup::Multistream,
        1,
        Some(1),
        2,
        Some(2),
        "FANOUTWO",
        "Writes to two output streams.",
        NONE,
        NONE,
    ),
    entry(
        "FILLUP",
        PaletteGroup::Multistream,
        2,
        Some(2),
        1,
        Some(1),
        "FILLUP",
        "Fills from a second input when the first is short.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "THREEWAY",
        PaletteGroup::Multistream,
        1,
        Some(1),
        3,
        Some(3),
        "THREEWAY",
        "Splits records across three output streams.",
        NONE,
        THREE_OUT,
    ),
    entry(
        "3WAY",
        PaletteGroup::Multistream,
        1,
        Some(1),
        3,
        Some(3),
        "3WAY",
        "Same as THREEWAY: split records across three output streams.",
        NONE,
        THREE_OUT,
    ),
    entry(
        "HOLE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        0,
        Some(0),
        "HOLE",
        "Reads records and throws them away.",
        NONE,
        NONE,
    ),
    entry(
        "SPEC",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SPEC item [item…]",
        "Builds each output record from listed input columns, fields, or literals.",
        NONE,
        NONE,
    ),
    entry(
        "SPECS",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SPECS item [item…]",
        "Same as SPEC: build output records from a specification list.",
        NONE,
        NONE,
    ),
    entry(
        "COPY",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "COPY",
        "Copies each record from input 0 to output 0.",
        NONE,
        NONE,
    ),
    entry(
        "BETWEEN",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "BETWEEN /start/ /end/",
        "Keeps records from a start string through an end string.",
        NONE,
        IN_RANGE,
    ),
    entry(
        "INSIDE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "INSIDE /start/ /end/",
        "Keeps records strictly between a start string and an end string.",
        NONE,
        IN_RANGE,
    ),
    entry(
        "NOTINSIDE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NOTINSIDE /start/ /end/",
        "Keeps records that INSIDE would not keep.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "NINSIDE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NINSIDE /start/ /end/",
        "Same as NOTINSIDE: keep records that INSIDE would not keep.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "OUTSIDE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "OUTSIDE /start/ /end/",
        "Keeps records that BETWEEN would not keep.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "SPLIT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SPLIT [AT delimited-string]",
        "Splits each record at a separator into several records.",
        NONE,
        NONE,
    ),
    entry(
        "COLLATE",
        PaletteGroup::Multistream,
        2,
        None,
        1,
        Some(2),
        "COLLATE",
        "Merges matching keys from several sorted inputs.",
        TABLE_IN,
        NONE,
    ),
    entry(
        "COMBINE",
        PaletteGroup::Multistream,
        1,
        None,
        1,
        Some(1),
        "COMBINE",
        "Combines records from several inputs into one stream.",
        NONE,
        NONE,
    ),
    entry(
        "DEAL",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        None,
        "DEAL",
        "Sends records round-robin to the connected outputs.",
        NONE,
        NONE,
    ),
    entry(
        "GATHER",
        PaletteGroup::Multistream,
        1,
        None,
        1,
        Some(1),
        "GATHER",
        "Reads several inputs in stream order into one output.",
        NONE,
        NONE,
    ),
    entry(
        "MERGE",
        PaletteGroup::Multistream,
        2,
        None,
        1,
        Some(1),
        "MERGE [key…]",
        "Merges sorted inputs by key into one sorted output.",
        TABLE_IN,
        NONE,
    ),
    entry(
        "JOIN",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(1),
        "JOIN [n|*]",
        "Joins consecutive records into one.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "JOINCONT",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "JOINCONT",
        "Joins continuation records onto the previous record.",
        NONE,
        NONE,
    ),
    entry(
        "CHOP",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "CHOP n",
        "Cuts each record to a maximum length.",
        NONE,
        NONE,
    ),
    entry(
        "TRUNCATE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "TRUNCATE n",
        "Same as CHOP: cut each record to a maximum length.",
        NONE,
        NONE,
    ),
    entry(
        "UNIQUE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "UNIQUE",
        "Writes the first record of each run of duplicates; extras leave on output 1.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "DUPLICATE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(1),
        "DUPLICATE [n]",
        "Writes each record n times.",
        NONE,
        NONE,
    ),
    entry(
        "PICK",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(1),
        "PICK expression",
        "Keeps records for which an expression is true.",
        NONE,
        NONE,
    ),
    entry(
        "ZONE",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(1),
        "ZONE columns | nested-stage",
        "Restricts a nested stage to a column range.",
        NONE,
        NONE,
    ),
    entry(
        "CASEI",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(1),
        "CASEI nested-stage",
        "Runs a nested stage with case-insensitive matching.",
        NONE,
        NONE,
    ),
    entry(
        "NOT",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NOT nested-stage",
        "Runs a nested stage and swaps its primary and secondary outputs.",
        NONE,
        NONE,
    ),
    entry(
        "PREFACE",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(1),
        "PREFACE",
        "Writes records from input 1, then copies input 0.",
        BODY_PREFACE,
        NONE,
    ),
    entry(
        "APPEND",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(1),
        "APPEND",
        "Copies input 0, then writes records from input 1.",
        BODY_APPEND,
        NONE,
    ),
    entry(
        "LOOKUP",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(3),
        "LOOKUP",
        "Looks up each input record in a table on input 1.",
        LOOKUP_IN,
        LOOKUP_OUT,
    ),
    entry(
        "ELASTIC",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "ELASTIC",
        "Buffers records so a later stage can read without stalling a producer.",
        NONE,
        NONE,
    ),
    entry(
        "GATE",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(1),
        "GATE",
        "Passes data from input 0 while input 1 is open.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "IF",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(2),
        "IF nested-stage",
        "Runs a nested stage; output 0 is the true path and output 1 the false path.",
        NONE,
        TRUE_FALSE,
    ),
    entry(
        "DAM",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "DAM",
        "Holds records until a paired stage is ready, then releases them.",
        NONE,
        NONE,
    ),
    entry(
        "JUXTAPOSE",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(2),
        "JUXTAPOSE",
        "Prefixes the last record from input 0 onto each record from input 1.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "SYNCHRONISE",
        PaletteGroup::Multistream,
        2,
        Some(2),
        1,
        Some(2),
        "SYNCHRONISE",
        "Reads two inputs in lock-step and writes paired records.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "SYNCHRONIZE",
        PaletteGroup::Multistream,
        2,
        Some(2),
        1,
        Some(2),
        "SYNCHRONIZE",
        "Same as SYNCHRONISE: read two inputs in lock-step.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "PREDSELECT",
        PaletteGroup::Multistream,
        1,
        Some(2),
        1,
        Some(2),
        "PREDSELECT nested-stage",
        "Selects records using a nested predicate stage.",
        DATA_CTRL,
        NONE,
    ),
    entry(
        "NOEOFBACK",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "NOEOFBACK",
        "Stops an end-of-file on output from closing the input.",
        NONE,
        NONE,
    ),
    entry(
        "NOTEOFBACK",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "NOTEOFBACK",
        "Same as NOEOFBACK: do not close input when output ends.",
        NONE,
        NONE,
    ),
    entry(
        "EOFBACK",
        PaletteGroup::Multistream,
        1,
        Some(1),
        1,
        Some(1),
        "EOFBACK nested-stage",
        "Runs a nested stage and closes input when that stage ends.",
        NONE,
        NONE,
    ),
    entry(
        "AGGRC",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "AGGRC",
        "Sets the pipeline return code from the records it reads.",
        NONE,
        NONE,
    ),
    entry(
        "DELAY",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "DELAY interval",
        "Waits the given interval before copying each record.",
        NONE,
        NONE,
    ),
    entry(
        "BEAT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "BEAT interval [marker]",
        "Copies records; writes a marker on output 1 if none arrive in time.",
        NONE,
        NONE,
    ),
    entry(
        "UPDATE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(2),
        1,
        Some(2),
        "UPDATE",
        "Applies update records from input 1 onto a master on input 0.",
        TABLE_IN,
        MASTER_UPD,
    ),
    entry(
        "PIPCMD",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "PIPCMD",
        "Issues a pipeline command from the records it reads.",
        NONE,
        NONE,
    ),
    entry(
        "PIPESTOP",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        0,
        Some(0),
        "PIPESTOP",
        "Stops the pipeline.",
        NONE,
        NONE,
    ),
    entry(
        "RUNPIPE",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "RUNPIPE specification",
        "Runs another pipeline specification.",
        NONE,
        NONE,
    ),
    entry(
        "XLATE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "XLATE table",
        "Translates bytes in each record using a named table.",
        NONE,
        NONE,
    ),
    entry(
        "TRANSLATE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "TRANSLATE table",
        "Same as XLATE: translate bytes using a named table.",
        NONE,
        NONE,
    ),
    entry(
        "INSERT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "INSERT position string",
        "Inserts a string at a column in each record.",
        NONE,
        NONE,
    ),
    entry(
        "OVERLAY",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "OVERLAY position string",
        "Overlays a string onto columns of each record.",
        NONE,
        NONE,
    ),
    entry(
        "PAD",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "PAD LEFT|RIGHT n [string]",
        "Pads each record on the left or right to a length.",
        NONE,
        NONE,
    ),
    entry(
        "REVERSE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "REVERSE",
        "Reverses the bytes of each record.",
        NONE,
        NONE,
    ),
    entry(
        "RETAB",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "RETAB [tab]",
        "Replaces runs of spaces with tab characters.",
        NONE,
        NONE,
    ),
    entry(
        "UNTAB",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "UNTAB [tab]",
        "Expands tab characters to spaces.",
        NONE,
        NONE,
    ),
    entry(
        "64ENCODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "64ENCODE",
        "Encodes records as base64.",
        NONE,
        NONE,
    ),
    entry(
        "64DECODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "64DECODE",
        "Decodes base64 records.",
        NONE,
        NONE,
    ),
    entry(
        "QPENCODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "QPENCODE",
        "Encodes records as quoted-printable.",
        NONE,
        NONE,
    ),
    entry(
        "QPDECODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "QPDECODE",
        "Decodes quoted-printable records.",
        NONE,
        NONE,
    ),
    entry(
        "SNAKE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SNAKE width",
        "Wraps records to a width, continuing onto following records.",
        NONE,
        NONE,
    ),
    entry(
        "SPACE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SPACE",
        "Normalises runs of whitespace in each record.",
        NONE,
        NONE,
    ),
    entry(
        "TOKENISE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "TOKENISE [separator]",
        "Splits each record into tokens.",
        NONE,
        NONE,
    ),
    entry(
        "TOKENIZE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "TOKENIZE [separator]",
        "Same as TOKENISE: split each record into tokens.",
        NONE,
        NONE,
    ),
    entry(
        "FIND",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "FIND string",
        "Keeps records that begin with the given string.",
        NONE,
        MATCHED,
    ),
    entry(
        "NFIND",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NFIND string",
        "Keeps records that do not begin with the given string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "NOTFIND",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "NOTFIND string",
        "Same as NFIND: keep records that do not begin with the given string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "FRLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "FRLABEL string",
        "Starts copying when a record begins with the given string.",
        NONE,
        MATCHED,
    ),
    entry(
        "FROMLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "FROMLABEL string",
        "Same as FRLABEL: start copying at a leading string.",
        NONE,
        MATCHED,
    ),
    entry(
        "TOLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "TOLABEL string",
        "Copies until a record begins with the given string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "WHILELABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "WHILELABEL string",
        "Copies while records begin with the given string.",
        NONE,
        MATCHED,
    ),
    entry(
        "STRFIND",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRFIND delimited-string",
        "Keeps records that begin with a delimited string.",
        NONE,
        MATCHED,
    ),
    entry(
        "STRNFIND",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRNFIND delimited-string",
        "Keeps records that do not begin with a delimited string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "STRFRLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRFRLABEL delimited-string",
        "Starts copying when a record begins with a delimited string.",
        NONE,
        MATCHED,
    ),
    entry(
        "STRFROMLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRFROMLABEL delimited-string",
        "Same as STRFRLABEL: start copying at a delimited leading string.",
        NONE,
        MATCHED,
    ),
    entry(
        "STRTOLABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRTOLABEL delimited-string",
        "Copies until a record begins with a delimited string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "STRWHILELABEL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "STRWHILELABEL delimited-string",
        "Copies while records begin with a delimited string.",
        NONE,
        MATCHED,
    ),
    entry(
        "STRLITERAL",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "STRLITERAL [delimited-string]",
        "Writes one record from a delimited string.",
        NONE,
        NONE,
    ),
    entry(
        "SPILL",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SPILL width",
        "Writes records that exceed a width onto the next record.",
        NONE,
        NONE,
    ),
    entry(
        "FRTARGET",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "FRTARGET delimited-string",
        "Starts copying when a record contains the given string.",
        NONE,
        MATCHED,
    ),
    entry(
        "FROMTARGET",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "FROMTARGET delimited-string",
        "Same as FRTARGET: start copying when a record contains a string.",
        NONE,
        MATCHED,
    ),
    entry(
        "TOTARGET",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "TOTARGET delimited-string",
        "Copies until a record contains the given string.",
        NONE,
        UNMATCHED_FIRST,
    ),
    entry(
        "ABBREV",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "ABBREV min word",
        "Keeps records whose first word abbreviates a given word.",
        NONE,
        MATCHED,
    ),
    entry(
        "SUBSTRING",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "SUBSTRING start [length]",
        "Writes a substring of each record.",
        NONE,
        NONE,
    ),
    entry(
        "VERIFY",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "VERIFY [NOT] set",
        "Keeps records whose characters all belong to a set.",
        NONE,
        MATCHED,
    ),
    entry(
        "ALL",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(1),
        "ALL nested-stage",
        "Runs a nested stage against every record.",
        NONE,
        NONE,
    ),
    entry(
        "WILDCARD",
        PaletteGroup::Selection,
        1,
        Some(1),
        1,
        Some(2),
        "WILDCARD pattern",
        "Keeps records that match a wildcard pattern.",
        NONE,
        MATCHED,
    ),
    entry(
        "ESCAPE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "ESCAPE character",
        "Prefixes a given character with an extra copy of itself.",
        NONE,
        NONE,
    ),
    entry(
        "XRANGE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "XRANGE [from [to]]",
        "Writes a range of byte values as records.",
        NONE,
        NONE,
    ),
    entry(
        "RANDOM",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "RANDOM [n] [FROM a TO b]",
        "Writes random numbers as records.",
        NONE,
        NONE,
    ),
    entry(
        "DIGEST",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "DIGEST SHA1|SHA256|MD5",
        "Writes a message digest of the concatenated input.",
        NONE,
        NONE,
    ),
    entry(
        "DEBLOCK",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "DEBLOCK [BYTES n | …]",
        "Splits a byte stream into records by a blocking rule.",
        NONE,
        NONE,
    ),
    entry(
        "PARCEL",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "PARCEL",
        "Groups records into parcels.",
        NONE,
        NONE,
    ),
    entry(
        "HTTPSPLIT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "HTTPSPLIT",
        "Splits an HTTP body into records.",
        NONE,
        NONE,
    ),
    entry(
        "URLDEBLOCK",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "URLDEBLOCK",
        "Splits a URL-encoded body into records.",
        NONE,
        NONE,
    ),
    entry(
        "STEM",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "STEM name",
        "Reads or writes a REXX stem variable.",
        NONE,
        NONE,
    ),
    entry(
        "VAR",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "VAR name",
        "Reads or writes a REXX variable.",
        NONE,
        NONE,
    ),
    entry(
        "VARSET",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        "VARSET name",
        "Sets a REXX variable from the records it reads.",
        NONE,
        NONE,
    ),
    entry(
        "VARFETCH",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "VARFETCH name",
        "Writes the value of a REXX variable.",
        NONE,
        NONE,
    ),
    entry(
        "REXXVARS",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "REXXVARS",
        "Lists REXX variables as records.",
        NONE,
        NONE,
    ),
    entry(
        "VARLOAD",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        "VARLOAD",
        "Loads REXX variables from records.",
        NONE,
        NONE,
    ),
    entry(
        "VARDROP",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        0,
        Some(0),
        "VARDROP name",
        "Drops a REXX variable.",
        NONE,
        NONE,
    ),
    entry(
        "DATECONVERT",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "DATECONVERT [FROM fmt] [TO fmt]",
        "Converts the first word of each record between date formats.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "GETFILES",
        PaletteGroup::DeviceDrivers,
        1,
        Some(1),
        1,
        Some(2),
        "GETFILES",
        "Reads host files whose names arrive as input records.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "GREG2SEC",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "GREG2SEC",
        "Converts a Gregorian timestamp to seconds since 1970-01-01 UTC.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "SEC2GREG",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "SEC2GREG",
        "Converts seconds since 1970-01-01 UTC to a Gregorian timestamp.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "STACK",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "STACK",
        "Reads or writes the program stack.",
        NONE,
        NONE,
    ),
    entry(
        "SUBCOM",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "SUBCOM name",
        "Sends records to a named subcommand environment.",
        NONE,
        NONE,
    ),
    entry(
        "SYSVAR",
        PaletteGroup::DeviceDrivers,
        0,
        Some(0),
        1,
        Some(1),
        "SYSVAR name",
        "Writes a named system variable.",
        NONE,
        NONE,
    ),
    entry(
        "TIMESTAMP",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        1,
        Some(1),
        "TIMESTAMP",
        "Writes a timestamp, or prefixes one to each record.",
        NONE,
        NONE,
    ),
    #[cfg(feature = "http")]
    entry(
        "HTTP",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        1,
        Some(2),
        "HTTP [GET|POST|PUT|PATCH|DELETE|HEAD] [url] [BODY RECORD | BODY $field] [JSON] [INTO $field | ENVELOPE | LINES] [HEADER key value | HEADER key ENV variable]... [BEARER ENV variable] [OK codes] [TIMEOUT seconds] [RETRY n] [PARALLEL n] [LIMIT n] [WRITE]",
        "Sends an HTTP request for the url, or one request per input record. Successful replies go to the primary output. Failures go to the secondary output when it is connected.",
        NONE,
        HTTP_OUT,
    ),
    #[cfg(feature = "llm")]
    entry(
        "LLM",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        1,
        Some(2),
        "LLM provider:model dstring [JSON] [INTO $field] [SYSTEM dstring] [KEY ENV variable | TOKEN ENV variable] [ENDPOINT url] [TIMEOUT seconds] [RETRY n] [PARALLEL n] [LIMIT n]",
        "Sends a prompt to a language model, or one prompt per input record. Providers are openai, azure, ollama, and openrouter. Successful replies go to the primary output. Failures go to the secondary output when it is connected. Opening a graph does not call a model.",
        NONE,
        LLM_OUT,
    ),
    #[cfg(feature = "parquet")]
    entry(
        "PARQUET",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "PARQUET path [$column ...] | PARQUET WRITE path [SNAPPY|ZSTD|GZIP|LZ4|UNCOMPRESSED]",
        "Reads a Parquet file or a Spark-style folder of part files as JSON object records, or WRITE JSON object records to a Parquet file. The reader must be first. WRITE must not be first; it copies records through when its output is connected. SNAPPY is the default codec.",
        NONE,
        NONE,
    ),
    #[cfg(feature = "arrow")]
    entry(
        "ARROW",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "ARROW path [$column ...] | ARROW WRITE path [LZ4|ZSTD|UNCOMPRESSED] [STREAM]",
        "Reads an Arrow IPC file or stream, or a folder of part files, as JSON object records, or WRITE JSON object records to an Arrow IPC file or stream. The reader must be first. WRITE must not be first; it copies records through when its output is connected. Uncompressed IPC file format is the default.",
        NONE,
        NONE,
    ),
    #[cfg(feature = "sqlite")]
    entry(
        "SQLITE",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "SQLITE path table | SQLITE path /SELECT .../ | SQLITE WRITE path table [APPEND|REPLACE]",
        "Reads a SQLite table, or a delimited SQL query, as JSON object records, or WRITE JSON object records into a SQLite table. The reader must be first and opens the file read-only. WRITE must not be first; it copies records through when its output is connected. APPEND is the default; REPLACE drops and recreates the table.",
        NONE,
        NONE,
    ),
    #[cfg(feature = "excel")]
    entry(
        "EXCEL",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "EXCEL path [SHEET sheet] [RANGE A1:Z99] [NOHEADERS] | EXCEL WRITE path [SHEET name]",
        "Reads a workbook sheet as JSON object records, or WRITE JSON object records to an .xlsx file. The reader must be first. SHEET is an exact name or a 1-based index; the first sheet is the default. RANGE limits the cells. The first row is the header unless NOHEADERS, which names columns col1, col2, and so on. WRITE must not be first; it copies records through when its output is connected. Sheet1 is the default sheet name on WRITE.",
        NONE,
        NONE,
    ),
    #[cfg(feature = "gsheets")]
    entry(
        "GSHEETS",
        PaletteGroup::DeviceDrivers,
        0,
        Some(1),
        0,
        Some(1),
        "GSHEETS url-or-id [SHEET sheet] [RANGE A1:Z99] [NOHEADERS] [TOKEN ENV variable] [KEYFILE path] | GSHEETS WRITE url-or-id [SHEET sheet] [RANGE A1:Z99] [APPEND|REPLACE] [TOKEN ENV variable] [KEYFILE path]",
        "Reads a Google spreadsheet as JSON object records, or WRITE JSON object records into a spreadsheet. The reader must be first. A public sheet needs no credentials. TOKEN ENV or KEYFILE is required to read a private sheet and to WRITE. REPLACE is the default on WRITE; APPEND adds rows. WRITE must not be first; it copies records through when its output is connected.",
        NONE,
        NONE,
    ),
    entry(
        "JSON",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "JSON ARRAY|OBJECTS|GET|SET|ADD|…",
        "Reads and writes JSON rows: arrays, objects, and field get/set/add.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "CSV",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(2),
        "CSV [READ|WRITE] [options]",
        "Reads or writes comma-separated rows.",
        NONE,
        FOUND_MISS,
    ),
    entry(
        "UNTAG",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "UNTAG [BLANK]",
        "Removes HTML and XML tags from each record and writes the text that remains. BLANK writes a space for each tag.",
        NONE,
        NONE,
    ),
    entry(
        "HTMLDECODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "HTMLDECODE [BLANK]",
        "Converts HTML character references to characters. BLANK writes a space for a non-breaking space.",
        NONE,
        NONE,
    ),
    entry(
        "HTMLENCODE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "HTMLENCODE",
        "Writes &, <, >, quotes, and apostrophes as HTML character references so the text can go into HTML.",
        NONE,
        NONE,
    ),
    entry(
        "HTMLTABLE",
        PaletteGroup::FiltersAndReformatting,
        1,
        Some(1),
        1,
        Some(1),
        "HTMLTABLE [number | ALL] [CONTAINING delimitedString] [SEPARATOR xorc | TAB] [CSV] [NOHEADER] [REFERENCES]",
        "Reads HTML and writes one record per table row. Cells are separated by a tab. Tags come off, character references decode, and cell blanks collapse.",
        NONE,
        NONE,
    ),
];

/// Every catalog row, in registration order.
pub fn all_catalog_entries() -> &'static [StageCatalogEntry] {
    CATALOG
}

/// Exact catalog row for a canonical registered name (case-insensitive).
pub fn catalog_entry(name: &str) -> Option<&'static StageCatalogEntry> {
    let key = name.to_ascii_uppercase();
    CATALOG.iter().find(|e| e.name == key)
}

/// Resolve abbreviations through the registry, then the catalog.
pub fn catalog_lookup(verb: &str, registry: &StageRegistry) -> Option<&'static StageCatalogEntry> {
    if is_language_stage_verb(verb) {
        return None;
    }
    if let Some(e) = catalog_entry(verb) {
        return Some(e);
    }
    registry.canonical_name(verb).and_then(catalog_entry)
}

/// Default display word for a numbered connection point, if the catalog has one.
pub fn default_stream_word(
    entry: &StageCatalogEntry,
    output: bool,
    stream: u32,
) -> Option<&'static str> {
    let table = if output {
        entry.output_labels
    } else {
        entry.input_labels
    };
    table.iter().find(|(s, _)| *s == stream).map(|(_, w)| *w)
}

/// Stream numbers to draw: catalog minimum, plus any connected stream, including gaps.
pub fn streams_to_show(bounds: StreamBounds, connected: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut n = bounds.min;
    let mut hi: Option<u32> = None;
    for s in connected {
        hi = Some(hi.map_or(s, |h| h.max(s)));
    }
    if let Some(h) = hi {
        n = n.max(h.saturating_add(1));
    }
    (0..n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::register_builtins;
    use std::collections::HashSet;

    #[test]
    fn catalog_matches_registry_names() {
        let mut reg = StageRegistry::new();
        register_builtins(&mut reg);
        let registered: HashSet<String> = reg
            .registered_names()
            .into_iter()
            .map(|s| s.to_string())
            .collect();
        let catalog: HashSet<String> = CATALOG.iter().map(|e| e.name.to_string()).collect();
        let missing: Vec<_> = registered.difference(&catalog).cloned().collect();
        let extra: Vec<_> = catalog.difference(&registered).cloned().collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "catalog vs registry\nmissing from catalog: {missing:?}\nextra in catalog: {extra:?}"
        );
        assert_eq!(CATALOG.len(), registered.len());
    }

    #[test]
    fn catalog_help_is_plain() {
        for e in CATALOG {
            let blob = format!("{} {} {}", e.help, e.syntax, e.group.label()).to_ascii_lowercase();
            for banned in ["cms pipelines", "z/vm", "ibm", "debugger", "lane"] {
                assert!(
                    !blob.contains(banned),
                    "{} help/syntax mentions {banned}: {}",
                    e.name,
                    e.help
                );
            }
            assert!(!e.help.is_empty(), "{}", e.name);
            assert!(!e.syntax.is_empty(), "{}", e.name);
        }
    }

    #[test]
    fn locate_has_matched_unmatched_and_two_outputs() {
        let e = catalog_entry("LOCATE").unwrap();
        assert_eq!(e.group, PaletteGroup::Selection);
        assert_eq!(e.outputs.min, 1);
        assert_eq!(e.outputs.max, Some(2));
        assert_eq!(default_stream_word(e, true, 0), Some("matched"));
        assert_eq!(default_stream_word(e, true, 1), Some("unmatched"));
        let labeled = e.output_labels.iter().map(|(s, _)| *s);
        let shown = streams_to_show(e.outputs, [0].into_iter().chain(labeled));
        assert_eq!(shown, vec![0, 1]);
    }

    #[test]
    fn fanout_does_not_invent_extra_unused_outputs() {
        let e = catalog_entry("FANOUT").unwrap();
        assert_eq!(e.outputs.max, None);
        assert_eq!(streams_to_show(e.outputs, [0]), vec![0]);
        assert_eq!(streams_to_show(e.outputs, [0, 2]), vec![0, 1, 2]);
    }

    #[test]
    fn lookup_resolves_abbreviation() {
        let reg = StageRegistry::default();
        let e = catalog_lookup("CONS", &reg).expect("CONSOLE abbrev");
        assert_eq!(e.name, "CONSOLE");
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
    }

    #[test]
    fn language_stages_have_no_catalog_row() {
        let reg = StageRegistry::default();
        assert!(catalog_lookup("upper.py", &reg).is_none());
        assert!(catalog_lookup("REXX", &reg).is_none());
        assert!(is_language_stage_verb("script.rexx"));
    }

    #[test]
    fn html_text_stages_are_filters() {
        for name in ["UNTAG", "HTMLDECODE", "HTMLENCODE", "HTMLTABLE"] {
            let e = catalog_entry(name).unwrap();
            assert_eq!(e.group, PaletteGroup::FiltersAndReformatting);
            assert_eq!(e.inputs.min, 1);
            assert_eq!(e.inputs.max, Some(1));
            assert_eq!(e.outputs.min, 1);
            assert_eq!(e.outputs.max, Some(1));
        }
        assert!(catalog_entry("UNTAG").unwrap().syntax.contains("BLANK"));
        assert!(catalog_entry("HTMLDECODE")
            .unwrap()
            .syntax
            .contains("BLANK"));
        assert_eq!(catalog_entry("HTMLENCODE").unwrap().syntax, "HTMLENCODE");
        assert!(catalog_entry("HTMLTABLE")
            .unwrap()
            .syntax
            .contains("CONTAINING"));
    }

    #[cfg(feature = "http")]
    #[test]
    fn http_is_device_driver_with_ok_failed() {
        let e = catalog_entry("HTTP").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.max, Some(2));
        assert_eq!(default_stream_word(e, true, 0), Some("ok"));
        assert_eq!(default_stream_word(e, true, 1), Some("failed"));
    }

    #[cfg(feature = "llm")]
    #[test]
    fn llm_is_device_driver_with_ok_failed() {
        let e = catalog_entry("LLM").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.max, Some(2));
        assert!(e.syntax.contains("provider:model"));
        assert!(e.syntax.contains("KEY ENV"));
        assert!(e.syntax.contains("ENDPOINT"));
        assert_eq!(default_stream_word(e, true, 0), Some("ok"));
        assert_eq!(default_stream_word(e, true, 1), Some("failed"));
        let help = e.help.to_ascii_lowercase();
        assert!(help.contains("language model"));
        assert!(help.contains("openrouter"));
        assert!(help.contains("openai"));
        assert!(help.contains("azure"));
        assert!(help.contains("ollama"));
        assert!(!help.contains("lane"));
        assert!(!help.contains("debugger"));
        assert!(!help.contains("ibm"));
    }

    #[cfg(feature = "parquet")]
    #[test]
    fn parquet_is_device_driver_with_reader_and_writer() {
        let e = catalog_entry("PARQUET").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.min, 0);
        assert_eq!(e.outputs.max, Some(1));
        assert!(e.syntax.contains("$column"));
        assert!(e.syntax.contains("WRITE"));
        assert!(e.help.to_ascii_lowercase().contains("write"));
        assert!(e.help.to_ascii_lowercase().contains("folder"));
    }

    #[cfg(feature = "arrow")]
    #[test]
    fn arrow_is_device_driver_with_reader_and_writer() {
        let e = catalog_entry("ARROW").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.min, 0);
        assert_eq!(e.outputs.max, Some(1));
        assert!(e.syntax.contains("$column"));
        assert!(e.syntax.contains("WRITE"));
        assert!(e.syntax.contains("STREAM"));
        assert!(e.help.to_ascii_lowercase().contains("write"));
        assert!(e.help.to_ascii_lowercase().contains("folder"));
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn sqlite_is_device_driver_with_reader_and_writer() {
        let e = catalog_entry("SQLITE").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.min, 0);
        assert_eq!(e.outputs.max, Some(1));
        assert!(e.syntax.contains("SELECT"));
        assert!(e.syntax.contains("WRITE"));
        assert!(e.syntax.contains("APPEND"));
        assert!(e.syntax.contains("REPLACE"));
        let help = e.help.to_ascii_lowercase();
        assert!(help.contains("write"));
        assert!(help.contains("read-only"));
        assert!(!help.contains("lane"));
        assert!(!help.contains("debugger"));
    }

    #[cfg(feature = "excel")]
    #[test]
    fn excel_is_device_driver_with_reader_and_writer() {
        let e = catalog_entry("EXCEL").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.min, 0);
        assert_eq!(e.outputs.max, Some(1));
        assert!(e.syntax.contains("SHEET"));
        assert!(e.syntax.contains("RANGE"));
        assert!(e.syntax.contains("NOHEADERS"));
        assert!(e.syntax.contains("WRITE"));
        let help = e.help.to_ascii_lowercase();
        assert!(help.contains("write"));
        assert!(help.contains("col1"));
        assert!(!help.contains("lane"));
        assert!(!help.contains("debugger"));
    }

    #[cfg(feature = "gsheets")]
    #[test]
    fn gsheets_is_device_driver_with_reader_and_writer() {
        let e = catalog_entry("GSHEETS").unwrap();
        assert_eq!(e.group, PaletteGroup::DeviceDrivers);
        assert_eq!(e.inputs.min, 0);
        assert_eq!(e.inputs.max, Some(1));
        assert_eq!(e.outputs.min, 0);
        assert_eq!(e.outputs.max, Some(1));
        assert!(e.syntax.contains("SHEET"));
        assert!(e.syntax.contains("RANGE"));
        assert!(e.syntax.contains("NOHEADERS"));
        assert!(e.syntax.contains("WRITE"));
        assert!(e.syntax.contains("APPEND"));
        assert!(e.syntax.contains("REPLACE"));
        assert!(e.syntax.contains("TOKEN ENV"));
        assert!(e.syntax.contains("KEYFILE"));
        let help = e.help.to_ascii_lowercase();
        assert!(help.contains("write"));
        assert!(help.contains("public"));
        assert!(!help.contains("lane"));
        assert!(!help.contains("debugger"));
    }

    #[test]
    fn palette_groups_include_user_buckets() {
        assert_eq!(PaletteGroup::ALL.len(), 6);
        assert_eq!(
            PaletteGroup::MyRexxAndPython.label(),
            "My REXX and Python stages"
        );
        assert_eq!(PaletteGroup::MyPipes.label(), "My pipes");
        assert!(PaletteGroup::MyPipes.is_user_bucket());
        assert!(!PaletteGroup::Selection.is_user_bucket());
    }
}
