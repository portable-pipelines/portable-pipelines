use pipe_core::StageFn;

use crate::builtins;

type Factory = Box<dyn Fn(Vec<String>) -> StageFn>;

struct Entry {
    /// Canonical IBM verb, stored uppercased.
    name: String,
    /// Minimum abbreviation length from the 1.1.11 diagram (full length = exact only).
    min_len: usize,
    factory: Factory,
}

/// Looks up built-in (and optionally user) stage verbs.
pub struct StageRegistry {
    entries: Vec<Entry>,
}

impl StageRegistry {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Register a verb that must be spelled in full (no diagram abbreviation).
    pub fn register<F>(&mut self, name: &str, f: F)
    where
        F: Fn(Vec<String>) -> StageFn + 'static,
    {
        let name = name.to_ascii_uppercase();
        self.register_abbrev(&name, name.len(), f);
    }

    /// Register a verb whose 1.1.11 syntax diagram shows a lowercase suffix.
    ///
    /// `min_len` is the length of the uppercase prefix (`UNIQue` → 4, `DUPlicate` → 3,
    /// `TRUNCate` → 5, `PREDSELect` → 7). Tokens shorter than that, or that are not
    /// a prefix of `name`, are not this verb.
    pub fn register_abbrev<F>(&mut self, name: &str, min_len: usize, f: F)
    where
        F: Fn(Vec<String>) -> StageFn + 'static,
    {
        let name = name.to_ascii_uppercase();
        debug_assert!(
            min_len >= 1 && min_len <= name.len(),
            "abbreviation length {min_len} is not valid for {name}"
        );
        self.entries.push(Entry {
            name,
            min_len,
            factory: Box::new(f),
        });
    }

    pub fn create(&self, verb: &str, args: Vec<String>) -> Option<StageFn> {
        self.find(verb).map(|e| (e.factory)(args))
    }

    pub fn contains(&self, verb: &str) -> bool {
        self.find(verb).is_some()
    }

    /// Canonical registered name for `verb`, including abbreviations.
    pub fn canonical_name(&self, verb: &str) -> Option<&str> {
        self.find(verb).map(|e| e.name.as_str())
    }

    /// Canonical registered names, including documented synonyms, in
    /// registration order.
    pub fn registered_names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn find(&self, verb: &str) -> Option<&Entry> {
        let key = verb.to_ascii_uppercase();
        if let Some(e) = self.entries.iter().find(|e| e.name == key) {
            return Some(e);
        }
        let mut found = None;
        for e in &self.entries {
            if matches_verb_abbrev(&key, &e.name, e.min_len) {
                if found.is_some() {
                    return None;
                }
                found = Some(e);
            }
        }
        found
    }
}

/// IBM verb abbreviation: `key` matches `name` when `min_len ≤ len(key) ≤ len(name)`.
fn matches_verb_abbrev(key: &str, name: &str, min_len: usize) -> bool {
    key.len() >= min_len && key.len() <= name.len() && name.starts_with(key)
}

impl Default for StageRegistry {
    fn default() -> Self {
        let mut r = Self::new();
        register_builtins(&mut r);
        r
    }
}

pub fn register_builtins(r: &mut StageRegistry) {
    // IBM Appendix A verbs only (plus documented synonyms). Mixed-case diagram
    // prefixes (1.1.11 Ch. 19) use register_abbrev; all-caps verbs are exact.
    r.register("LITERAL", |a| builtins::literal(a));
    r.register_abbrev("CONSOLE", 4, |a| builtins::console(a)); // CONSole p.303
    r.register_abbrev("TERMINAL", 4, |a| builtins::console(a)); // TERMinal p.303 synonym
                                                                // Portable line-oriented stand-in for CMS `disk` / `diskfast` family.
    r.register("DISK", |a| builtins::disk(a));
    // IBM file stages (1.1.11 pp.230, 237, 245); operand is a host path.
    r.register("<", |a| builtins::file_in(a));
    r.register(">", |a| builtins::file_replace(a));
    r.register(">>", |a| builtins::file_append(a));
    r.register("FILEBACK", |a| builtins::fileback(a)); // FILEBACK (z/VM); DISKBACK synonym
    r.register("DISKBACK", |a| builtins::diskback(a));
    r.register("FILERAND", |a| builtins::filerand(a)); // FILERAND; DISKRAND synonym
    r.register("DISKRAND", |a| builtins::diskrand(a));
    r.register_abbrev("FILEFAST", 5, |a| builtins::filefast(a)); // FILEfast
    r.register("DISKFAST", |a| builtins::diskfast(a));
    r.register("FILESLOW", |a| builtins::fileslow(a));
    r.register("DISKSLOW", |a| builtins::diskslow(a));
    r.register_abbrev("FILEUPDATE", 8, |a| builtins::fileupdate(a)); // FILEUPDAte
    r.register("DISKUPDATE", |a| builtins::diskupdate(a));
    r.register("CRC", |a| builtins::crc(a)); // CRC (CRC16I subset)
    r.register("INSTORE", |a| builtins::instore(a));
    r.register("OUTSTORE", |a| builtins::outstore(a));
    // Portable process runner; IBM COMMAND issues CMS/TSO commands.
    r.register("COMMAND", |a| builtins::command(a));
    r.register("CMD", |a| builtins::command(a)); // 1.1.11 p.300 synonym
    r.register("LOCATE", |a| builtins::locate(a));
    r.register("NLOCATE", |a| builtins::nlocate(a));
    r.register("NOTLOCATE", |a| builtins::nlocate(a)); // documented synonym
    r.register("TAKE", |a| builtins::take(a));
    r.register("DROP", |a| builtins::drop(a));
    r.register("STRIP", |a| builtins::strip(a));
    r.register("CHANGE", |a| builtins::change(a));
    r.register("COUNT", |a| builtins::count(a));
    r.register("SORT", |a| builtins::sort(a));
    r.register("BUFFER", |a| builtins::buffer(a));
    r.register("FANOUT", |a| builtins::fanout(a));
    r.register("FANIN", |a| builtins::fanin(a));
    r.register("FANINANY", |a| builtins::faninany(a));
    r.register("FANINTWO", |a| builtins::fanintwo(a)); // FANINTWO p.340 (diagram is all caps)
    r.register("FANOUTWO", |a| builtins::fanoutwo(a)); // FANOUTWO p.342 (diagram is all caps)
    r.register("FILLUP", |a| builtins::fillup(a)); // FILLUP p.345 (diagram is all caps)
    r.register("THREEWAY", |a| builtins::threeway(a)); // THREEWAY p.557 (diagram is all caps)
    r.register("3WAY", |a| builtins::threeway(a)); // p.557 Note 1 synonym
    r.register("HOLE", |a| builtins::hole(a));
    r.register("SPEC", |a| builtins::spec(a));
    r.register_abbrev("SPECS", 4, |a| builtins::spec(a)); // SPECs p.496 keyword → SPEC
    r.register_abbrev("COPY", 4, |a| builtins::copy(a)); // COPY p.305 (diagram is all caps)
    r.register("BETWEEN", |a| builtins::between(a)); // BETWEEN p.272 (diagram is all caps)
    r.register("INSIDE", |a| builtins::inside(a)); // INSIDE p.393 (diagram is all caps)
    r.register_abbrev("NOTINSIDE", 7, |a| builtins::notinside(a)); // NOTINSIDe p.442
    r.register("NINSIDE", |a| builtins::notinside(a)); // p.443 synonym
    r.register("OUTSIDE", |a| builtins::outside(a)); // OUTSIDE p.445 (diagram is all caps)
    r.register("SPLIT", |a| builtins::split(a));
    r.register("COLLATE", |a| builtins::collate(a)); // COLLATE p.295 (diagram is all caps)
    r.register("COMBINE", |a| builtins::combine(a)); // COMBINE p.298 (diagram is all caps)
    r.register("DEAL", |a| builtins::deal(a)); // DEAL p.313 (diagram is all caps)
    r.register("GATHER", |a| builtins::gather(a)); // GATHER p.366 (diagram is all caps)
    r.register("MERGE", |a| builtins::merge(a)); // MERGE p.436 (diagram is all caps)
    r.register("JOIN", |a| builtins::join(a));
    r.register("JOINCONT", |a| builtins::joincont(a));
    r.register("CHOP", |a| builtins::chop(a));
    r.register_abbrev("TRUNCATE", 5, |a| builtins::chop(a)); // TRUNCate p.289 synonym
    r.register_abbrev("UNIQUE", 4, |a| builtins::unique(a)); // UNIQue p.572
    r.register_abbrev("DUPLICATE", 3, |a| builtins::duplicate(a)); // DUPlicate p.334
    r.register("PICK", |a| builtins::pick(a)); // PICK p.454 (diagram is all caps)
    r.register("ZONE", |a| builtins::zone(a)); // ZONE p.610 (diagram is all caps)
    r.register("CASEI", |a| builtins::casei(a)); // CASEI p.285 (diagram is all caps)
    r.register("NOT", |a| builtins::not_stage(a)); // NOT p.441 (diagram is all caps)
    r.register("PREFACE", |a| builtins::preface(a)); // PREFACE p.461 (diagram is all caps)
    r.register("APPEND", |a| builtins::append(a)); // APPEND p.263 (diagram is all caps)
    r.register("LOOKUP", |a| builtins::lookup(a)); // LOOKUP p.416 (diagram is all caps)
    r.register("ELASTIC", |a| builtins::elastic(a)); // ELASTIC p.335 (diagram is all caps)
    r.register("GATE", |a| builtins::gate(a)); // GATE p.365 (diagram is all caps)
    r.register("IF", |a| builtins::if_stage(a)); // IF p.389 (diagram is all caps)
    r.register("DAM", |a| builtins::dam(a)); // DAM p.310 (diagram is all caps)
    r.register("JUXTAPOSE", |a| builtins::juxtapose(a)); // JUXTAPOSE p.403 (diagram is all caps)
                                                         // SYNChronise / SYNChronize p.536. Shared SYNC…SYNCHRONI prefixes resolve
                                                         // to the British spelling so the two synonym entries are not ambiguous.
    r.register_abbrev("SYNCHRONISE", 4, |a| builtins::synchronise(a));
    r.register_abbrev("SYNCHRONIZE", 10, |a| builtins::synchronise(a));
    r.register_abbrev("PREDSELECT", 7, |a| builtins::predselect(a)); // PREDSELect p.459
    r.register("NOEOFBACK", |a| builtins::noeofback(a)); // NOEOFBACK p.440 (diagram is all caps)
    r.register("NOTEOFBACK", |a| builtins::noeofback(a)); // p.441 synonym
    r.register("EOFBACK", |a| builtins::eofback(a)); // EOFBACK p.337 (diagram is all caps)
    r.register("AGGRC", |a| builtins::aggrc(a)); // AGGRC p.258 (diagram is all caps)
    r.register("DELAY", |a| builtins::delay(a)); // DELAY p.321 (diagram is all caps)
    r.register("BEAT", |a| builtins::beat(a)); // BEAT p.271 (diagram is all caps)
    r.register("UPDATE", |a| builtins::update(a)); // UPDATE p.576 (diagram is all caps)
    r.register("PIPCMD", |a| builtins::pipcmd(a)); // PIPCMD p.457 (diagram is all caps)
    r.register("PIPESTOP", |a| builtins::pipestop(a)); // PIPESTOP p.458 (diagram is all caps)
    r.register("RUNPIPE", |a| builtins::runpipe(a)); // RUNPIPE p.481 (diagram is all caps)
    r.register("XLATE", |a| builtins::xlate(a)); // XLATE p.604 (diagram is all caps)
    r.register_abbrev("TRANSLATE", 5, |a| builtins::xlate(a)); // TRANSlate p.604 synonym
    r.register("INSERT", |a| builtins::insert(a)); // INSERT p.392 (diagram is all caps)
    r.register_abbrev("OVERLAY", 4, |a| builtins::overlay(a)); // OVERlay p.447
    r.register("PAD", |a| builtins::pad(a)); // PAD p.451 (diagram is all caps)
    r.register("REVERSE", |a| builtins::reverse(a)); // REVERSE p.474 (diagram is all caps)
    r.register_abbrev("RETAB", 5, |a| builtins::retab(a)); // RETAB p.473 (diagram is all caps)
    r.register_abbrev("UNTAB", 5, |a| builtins::untab(a)); // UNTAB p.575 (diagram is all caps)
    r.register_abbrev("64ENCODE", 8, |a| builtins::encode64(a)); // 64ENCODE p.613 (diagram is all caps)
    r.register_abbrev("64DECODE", 8, |a| builtins::decode64(a)); // 64DECODE p.613 (diagram is all caps)
    r.register_abbrev("QPENCODE", 8, |a| builtins::qpencode(a)); // QPENCODE p.467 (diagram is all caps)
    r.register_abbrev("QPDECODE", 8, |a| builtins::qpdecode(a)); // QPDECODE p.466 (diagram is all caps)
    r.register("SNAKE", |a| builtins::snake(a)); // SNAKE p.491 (diagram is all caps)
    r.register("SPACE", |a| builtins::space(a)); // SPACE p.495 (diagram is all caps)
    r.register("TOKENISE", |a| builtins::tokenise(a)); // TOKENISE p.558 (diagram is all caps)
    r.register("TOKENIZE", |a| builtins::tokenise(a)); // p.558 synonym
    r.register("FIND", |a| builtins::find(a)); // FIND p.349 (diagram is all caps)
    r.register("NFIND", |a| builtins::nfind(a)); // NFIND p.438 (diagram is all caps)
    r.register("NOTFIND", |a| builtins::nfind(a)); // p.439 synonym
    r.register("FRLABEL", |a| builtins::frlabel(a)); // FRLABEL p.353 (diagram is all caps)
    r.register("FROMLABEL", |a| builtins::frlabel(a)); // p.353 synonym
    r.register("TOLABEL", |a| builtins::tolabel(a)); // TOLABEL p.559 (diagram is all caps)
    r.register("WHILELABEL", |a| builtins::whilelabel(a)); // WHILELABEL p.596 (diagram is all caps)
    r.register("STRFIND", |a| builtins::strfind(a)); // STRFIND p.349 / p.534 (diagram is all caps)
    r.register("STRNFIND", |a| builtins::strnfind(a)); // STRNFIND p.438 / p.534
    r.register("STRFRLABEL", |a| builtins::strfrlabel(a)); // STRFRLABEL p.353 / p.534
    r.register("STRFROMLABEL", |a| builtins::strfrlabel(a)); // p.534 synonym
    r.register("STRTOLABEL", |a| builtins::strtolabel(a)); // STRTOLABEL p.559 / p.534
                                                           // STRWHILElabel p.596: mixed-case suffix, min 8 (`STRWHILE`).
    r.register_abbrev("STRWHILELABEL", 8, |a| builtins::strwhilelabel(a));
    r.register("STRLITERAL", |a| builtins::strliteral(a)); // STRLITERAL p.412 / p.534
    r.register("SPILL", |a| builtins::spill(a)); // SPILL p.502 (diagram is all caps)
    r.register("FRTARGET", |a| builtins::frtarget(a)); // FRTARGET p.354 (diagram is all caps)
    r.register("FROMTARGET", |a| builtins::frtarget(a)); // p.355 synonym
    r.register("TOTARGET", |a| builtins::totarget(a)); // TOTARGET p.560 (diagram is all caps)
    r.register_abbrev("ABBREV", 6, |a| builtins::abbrev(a)); // ABBREV p.254 (diagram is all caps)
    r.register_abbrev("SUBSTRING", 6, |a| builtins::substring(a)); // SUBSTRing p.536
    r.register_abbrev("VERIFY", 6, |a| builtins::verify(a)); // VERIFY p.594 (diagram is all caps)
    r.register("ALL", |a| builtins::all(a)); // ALL p.259 (diagram is all caps)
    r.register("WILDCARD", |a| builtins::wildcard(a)); // WILDCARD p.597 (diagram is all caps)
    r.register("ESCAPE", |a| builtins::escape(a)); // ESCAPE p.337 (diagram is all caps)
    r.register_abbrev("XRANGE", 6, |a| builtins::xrange(a)); // XRANGE p.609 (diagram is all caps)
    r.register_abbrev("RANDOM", 6, |a| builtins::random(a)); // RANDOM p.469 (diagram is all caps)
    r.register_abbrev("DIGEST", 6, |a| builtins::digest(a)); // DIGEST p.326 (diagram is all caps)
    r.register_abbrev("DEBLOCK", 7, |a| builtins::deblock(a)); // DEBLOCK p.317 (diagram is all caps)
    r.register_abbrev("PARCEL", 6, |a| builtins::parcel(a)); // PARCEL p.452 (diagram is all caps)
    r.register_abbrev("HTTPSPLIT", 9, |a| builtins::httpsplit(a)); // HTTPSPLIT p.387 (diagram is all caps)
    r.register_abbrev("URLDEBLOCK", 10, |a| builtins::urldeblock(a)); // URLDEBLOCK p.577 (diagram is all caps)
    r.register("STEM", |a| builtins::stem(a)); // STEM p.528 (diagram is all caps)
    r.register("VAR", |a| builtins::var(a)); // VAR p.580 (diagram is all caps)
    r.register_abbrev("VARSET", 6, |a| builtins::varset(a)); // VARSET p.590 (diagram is all caps)
    r.register_abbrev("VARFETCH", 8, |a| builtins::varfetch(a)); // VARFETCH p.585 (diagram is all caps)
    r.register_abbrev("REXXVARS", 8, |a| builtins::rexxvars(a)); // REXXVARS p.477 (diagram is all caps)
    r.register_abbrev("VARLOAD", 7, |a| builtins::varload(a)); // VARLOAD p.587 (diagram is all caps)
    r.register("VARDROP", |a| builtins::vardrop(a)); // VARDROP p.583 (diagram is all caps)
    r.register("DATECONVERT", |a| builtins::dateconvert(a)); // DATECONVERT p.311
    r.register("GETFILES", |a| builtins::getfiles(a)); // GETFILES p.368
    r.register("GREG2SEC", |a| builtins::greg2sec(a)); // GREG2SEC p.369
    r.register("SEC2GREG", |a| builtins::sec2greg(a)); // SEC2GREG p.485
    r.register("STACK", |a| builtins::stack(a)); // STACK p.513
    r.register("SUBCOM", |a| builtins::subcom(a)); // SUBCOM p.534
    r.register("SYSVAR", |a| builtins::sysvar(a)); // SYSVAR p.541
    r.register("TIMESTAMP", |a| builtins::timestamp(a)); // TIMESTAMP p.557

    // Portable extensions (not IBM Appendix A / Chapter 19). Experimental.
    r.register("JSON", |a| builtins::json(a));
    r.register("CSV", |a| builtins::csv(a));
    #[cfg(feature = "http")]
    r.register("HTTP", |a| builtins::http(a));
    #[cfg(feature = "llm")]
    r.register("LLM", |a| builtins::llm(a));
    r.register("UNTAG", |a| builtins::untag(a));
    r.register("HTMLDECODE", |a| builtins::htmldecode(a));
    r.register("HTMLENCODE", |a| builtins::htmlencode(a));
    r.register("HTMLTABLE", |a| builtins::htmltable(a));
    #[cfg(feature = "parquet")]
    r.register("PARQUET", |a| builtins::parquet(a));
    #[cfg(feature = "arrow")]
    r.register("ARROW", |a| builtins::arrow(a));
    #[cfg(feature = "sqlite")]
    r.register("SQLITE", |a| builtins::sqlite(a));
    #[cfg(feature = "excel")]
    r.register("EXCEL", |a| builtins::excel(a));
    #[cfg(feature = "gsheets")]
    r.register("GSHEETS", |a| builtins::gsheets(a));
}
