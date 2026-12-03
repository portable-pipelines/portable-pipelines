use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Instant;

use crate::stream_names::{StreamIdentError, StreamNames};

thread_local! {
    /// RUNPIPE (p.481) intercepts CMS/TSO Pipelines messages. When set, the
    /// MESSAGE pipeline command and other issued messages are collected here
    /// instead of being written to the host terminal (stderr).
    static PIPELINE_MESSAGE_SINK: RefCell<Option<Rc<RefCell<Vec<String>>>>> =
        const { RefCell::new(None) };
}

/// Run `f` with pipeline messages collected into `sink` (RUNPIPE p.481).
///
/// Nested calls restore the previous sink. On CMS, messages go to the pipeline
/// message repository; this is the portable stand-in.
pub fn with_pipeline_message_sink<R>(sink: Rc<RefCell<Vec<String>>>, f: impl FnOnce() -> R) -> R {
    struct Guard(Option<Rc<RefCell<Vec<String>>>>);
    impl Drop for Guard {
        fn drop(&mut self) {
            PIPELINE_MESSAGE_SINK.with(|slot| slot.replace(self.0.take()));
        }
    }
    let prev = PIPELINE_MESSAGE_SINK.with(|slot| slot.replace(Some(sink)));
    let _guard = Guard(prev);
    f()
}

fn intercept_pipeline_message(text: &str) -> bool {
    PIPELINE_MESSAGE_SINK.with(|slot| {
        if let Some(buf) = slot.borrow().as_ref() {
            buf.borrow_mut().push(text.to_string());
            true
        } else {
            false
        }
    })
}

use crate::debug::DebugEventKind;
use crate::dispatcher::{AddPipeConnectors, CallPipeConnectors, Shared, StageId};
use crate::error::{PipeError, PipeResult};
use crate::record::{Record, StreamId};

/// Why a stage suspended into the dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitReason {
    Read,
    Write,
    Commit,
    CallPipe,
    /// Input or output can unblock the stage (ELASTIC).
    Io,
    /// Let every other currently-ready stage run (ELASTIC listening mode).
    Yield,
    /// Wall-clock deadline (DELAY / BEAT). Other stages keep running.
    Sleep,
    /// Waiting for the next helper-process protocol frame.
    Helper,
    /// Parked by a debug session after an I/O boundary.
    Debug,
}

fn suspend(shared: &Rc<RefCell<Shared>>, stage_id: StageId, reason: WaitReason) {
    let ptr = {
        let g = shared.borrow();
        g.stages[stage_id.0].yielder
    };
    assert!(!ptr.is_null(), "StageCtx used outside of a running stage");
    // Safety: pointer is set while this stage's coroutine body is live.
    unsafe { (*ptr).suspend(reason) };
}

pub(crate) fn suspend_callpipe(shared: &Rc<RefCell<Shared>>, stage_id: StageId) {
    suspend(shared, stage_id, WaitReason::CallPipe);
}

/// Park this stage until the dispatcher resumes it to poll a helper pipe.
pub fn wait_helper(shared: &Rc<RefCell<Shared>>, stage_id: StageId) {
    suspend(shared, stage_id, WaitReason::Helper);
}

/// Entry point for a stage body. Invoked once inside a stackful coroutine.
pub type StageFn = Box<dyn FnOnce(&mut StageCtx)>;

/// EOFREPORT mode (Author's Edition 1.1.11 p.643).
///
/// When not `Off`, a SHORT/SEVER on a matching stream is reported as RC 8
/// from PEEKTO / READTO / OUTPUT instead of looking like end-of-file (RC 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EofReport {
    #[default]
    Off,
    Current,
    Any,
    All,
}

/// Issue a pipeline message (MESSAGE / ISSUEMSG).
///
/// Without an interceptor this writes to stderr. RUNPIPE installs a sink so
/// the text is written to its primary output instead of the terminal (p.481).
pub fn issue_pipeline_message(text: impl AsRef<str>) {
    let text = text.as_ref();
    if !intercept_pipeline_message(text) {
        eprintln!("{text}");
    }
}

/// Dispatcher services exposed to stages (CMS READ / WRITE / COMMIT / …).
pub struct StageCtx {
    pub(crate) stage_id: StageId,
    pub(crate) shared: Rc<RefCell<Shared>>,
    selected_in: StreamId,
    selected_out: StreamId,
    /// Highest commit level reached by this stage.
    commit_level: i32,
    /// Record currently delayed (CMS DELAY).
    delayed: Option<Record>,
    /// Streams created by ADDSTREAM that may not yet be connected.
    defined_in: HashSet<u32>,
    defined_out: HashSet<u32>,
    /// User stream identifier names defined on this stage (ADDSTREAM, FANOUT/FANIN lists).
    stream_names: StreamNames,
    eof_report: EofReport,
    /// NOCOMMIT was issued. Auto-commit still happens before the stage body;
    /// this flag is recorded so REXX/PIPCMD can query it.
    nocommit: bool,
}

impl StageCtx {
    pub(crate) fn new(stage_id: StageId, shared: Rc<RefCell<Shared>>) -> Self {
        Self {
            stage_id,
            shared,
            selected_in: StreamId::PRIMARY,
            selected_out: StreamId::PRIMARY,
            commit_level: crate::COMMIT_INITIAL,
            delayed: None,
            defined_in: HashSet::new(),
            defined_out: HashSet::new(),
            stream_names: StreamNames::new(),
            eof_report: EofReport::Off,
            nocommit: false,
        }
    }

    pub fn stage_id(&self) -> StageId {
        self.stage_id
    }

    /// 1-based stage number in the spec, when this stage has an origin.
    pub fn origin_stage(&self) -> Option<u32> {
        self.shared.borrow().stages[self.stage_id.0]
            .origin
            .as_ref()
            .map(|o| o.stage)
    }

    /// Issue a non-fatal note once per distinct text on this stage.
    ///
    /// Writes to stderr (or the pipeline-message sink) and, in a debug
    /// session, records a [`DebugEventKind::Note`] on this stage.
    pub fn note(&mut self, text: impl Into<String>) {
        let text = text.into();
        {
            let mut g = self.shared.borrow_mut();
            if !g.stages[self.stage_id.0].notes.insert(text.clone()) {
                return;
            }
            g.emit_debug(self.stage_id, DebugEventKind::Note { text: text.clone() });
        }
        issue_pipeline_message(text);
    }

    /// Record a debug event and park this coroutine when the session asks to hold.
    fn debug_boundary(&mut self, kind: DebugEventKind) {
        if self.shared.borrow().debug.is_none() {
            return;
        }
        let hold = {
            let mut g = self.shared.borrow_mut();
            g.emit_debug(self.stage_id, kind.clone());
            g.debug
                .as_ref()
                .is_some_and(|d| d.borrow().should_hold_now(&kind))
        };
        if !hold {
            return;
        }
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_debug = true;
        }
        suspend(&self.shared, self.stage_id, WaitReason::Debug);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_debug = false;
        }
    }

    pub fn select_input(&mut self, stream: StreamId) {
        self.selected_in = stream;
    }

    pub fn select_output(&mut self, stream: StreamId) {
        self.selected_out = stream;
    }

    /// True when `stream` has a live output connection.
    pub fn output_connected(&self, stream: StreamId) -> bool {
        self.shared
            .borrow()
            .connections
            .iter()
            .any(|c| c.writer == self.stage_id && c.writer_stream == stream && !c.severed)
    }

    /// True when `stream` has a live input connection.
    pub fn input_connected(&self, stream: StreamId) -> bool {
        self.shared
            .borrow()
            .connections
            .iter()
            .any(|c| c.reader == self.stage_id && c.reader_stream == stream && !c.severed)
    }

    /// True when the selected input connection is a CALLPIPE loan from a caller.
    ///
    /// TOLABEL (and friends) leave a peeked leftover on a loaned input so the
    /// caller can read it after the nested pipeline returns.
    pub fn input_is_loaned(&self, stream: StreamId) -> bool {
        self.shared.borrow().input_is_loaned(self.stage_id, stream)
    }

    /// True when `stream` is not connected, is severed, or its producer has
    /// finished and no record is waiting (end-of-file).
    pub fn input_at_eof(&self, stream: StreamId) -> bool {
        let g = self.shared.borrow();
        match g
            .connections
            .iter()
            .find(|c| c.reader == self.stage_id && c.reader_stream == stream && !c.severed)
        {
            None => true,
            Some(c) => c.slot.is_none() && c.writer_done,
        }
    }

    /// True when the producer of `stream` has finished, even if a record is
    /// still sitting in the slot.
    ///
    /// [`Self::input_at_eof`] is false while that last record is waiting.
    /// COMBINE uses this so it can write the last record of a `*` /
    /// `KEYLENGTH` run before consuming it (1.1.11 p.299).
    pub fn input_producer_done(&self, stream: StreamId) -> bool {
        let g = self.shared.borrow();
        match g
            .connections
            .iter()
            .find(|c| c.reader == self.stage_id && c.reader_stream == stream && !c.severed)
        {
            None => true,
            Some(c) => c.writer_done,
        }
    }

    /// True when a record is sitting in the input slot (not EOF).
    pub fn input_record_ready(&self, stream: StreamId) -> bool {
        self.shared.borrow().input_has_record(self.stage_id, stream)
    }

    /// Clone the record in the selected input slot without consuming it.
    ///
    /// Returns `None` if the slot is empty (end-of-file or not yet written).
    /// Does not wait. Used with [`Self::input_record_ready`] so a stage can
    /// write before `read` consumes — IBM “strictly does not delay”.
    pub fn peek(&self) -> Option<Record> {
        if let Some(rec) = &self.delayed {
            return Some(rec.clone());
        }
        let mut g = self.shared.borrow_mut();
        if let Some(c) = g.connections.iter_mut().find(|c| {
            c.reader == self.stage_id && c.reader_stream == self.selected_in && !c.severed
        }) {
            if let Some(rec) = c.slot.clone() {
                c.reader_peeked = true;
                return Some(rec);
            }
        }
        None
    }

    /// True when the output slot can accept a record now (empty, severed, or
    /// unconnected).
    pub fn output_can_accept(&self, stream: StreamId) -> bool {
        self.shared
            .borrow()
            .output_can_accept(self.stage_id, stream)
    }

    /// Connected output streams of this stage, ascending by stream number.
    pub fn connected_outputs(&self) -> Vec<StreamId> {
        let mut v: Vec<StreamId> = self
            .shared
            .borrow()
            .connections
            .iter()
            .filter(|c| c.writer == self.stage_id && !c.severed)
            .map(|c| c.writer_stream)
            .collect();
        v.sort_by_key(|s| s.0);
        v.dedup();
        v
    }

    /// Connected input streams of this stage, ascending by stream number.
    pub fn connected_inputs(&self) -> Vec<StreamId> {
        let mut v: Vec<StreamId> = self
            .shared
            .borrow()
            .connections
            .iter()
            .filter(|c| c.reader == self.stage_id && !c.severed)
            .map(|c| c.reader_stream)
            .collect();
        v.sort_by_key(|s| s.0);
        v.dedup();
        v
    }

    pub fn selected_input(&self) -> StreamId {
        self.selected_in
    }

    pub fn selected_output(&self) -> StreamId {
        self.selected_out
    }

    pub fn commit_level(&self) -> i32 {
        self.commit_level
    }

    /// Primary is always defined. Other streams are defined when connected
    /// or after ADDSTREAM.
    pub fn input_defined(&self, stream: StreamId) -> bool {
        stream.0 == 0 || self.defined_in.contains(&stream.0) || self.input_connected(stream)
    }

    /// Primary is always defined. Other streams are defined when connected
    /// or after ADDSTREAM.
    pub fn output_defined(&self, stream: StreamId) -> bool {
        stream.0 == 0 || self.defined_out.contains(&stream.0) || self.output_connected(stream)
    }

    pub fn stream_names(&self) -> &StreamNames {
        &self.stream_names
    }

    pub fn stream_names_mut(&mut self) -> &mut StreamNames {
        &mut self.stream_names
    }

    /// Resolve a number, reserved word, or name defined on this stage.
    pub fn resolve_stream(&self, token: &str) -> Result<StreamId, StreamIdentError> {
        self.stream_names.resolve(token)
    }

    /// Bind a user name to a stream number on this stage.
    pub fn bind_stream_name(&mut self, name: &str, id: StreamId) -> Result<(), StreamIdentError> {
        self.stream_names.define(name, id)
    }

    /// Create a stream identifier (ADDSTREAM, p.640).
    ///
    /// `input` / `output` choose the side. When `number` is `None`, the next
    /// unused number (highest defined or connected, plus one) is assigned.
    /// Returns the stream number.
    pub fn add_stream(&mut self, input: bool, output: bool, number: Option<u32>) -> u32 {
        let n = number.unwrap_or_else(|| self.next_stream_number(input, output));
        if input {
            self.defined_in.insert(n);
        }
        if output {
            self.defined_out.insert(n);
        }
        n
    }

    fn next_stream_number(&self, input: bool, output: bool) -> u32 {
        let mut max = 0u32;
        let take_in = input || !output;
        let take_out = output || !input;
        if take_in {
            max = max.max(self.defined_in.iter().copied().max().unwrap_or(0));
            max = max.max(
                self.connected_inputs()
                    .iter()
                    .map(|s| s.0)
                    .max()
                    .unwrap_or(0),
            );
        }
        if take_out {
            max = max.max(self.defined_out.iter().copied().max().unwrap_or(0));
            max = max.max(
                self.connected_outputs()
                    .iter()
                    .map(|s| s.0)
                    .max()
                    .unwrap_or(0),
            );
        }
        max + 1
    }

    pub fn eof_report(&self) -> EofReport {
        self.eof_report
    }

    pub fn set_eof_report(&mut self, mode: EofReport) {
        self.eof_report = mode;
    }

    pub fn nocommit(&self) -> bool {
        self.nocommit
    }

    pub fn set_nocommit(&mut self, yes: bool) {
        self.nocommit = yes;
    }

    /// Map a severed input/output to a command RC, honouring EOFREPORT.
    ///
    /// Default (off): RC 12, same as end-of-file. With EOFREPORT: RC 8.
    pub fn severed_rc(&self) -> i32 {
        if matches!(self.eof_report, EofReport::Off) {
            12
        } else {
            8
        }
    }

    /// Commit to `level` (CMS COMMIT). Negotiates with peers before returning.
    pub fn commit(&mut self, level: i32) -> PipeResult<()> {
        {
            let g = self.shared.borrow();
            g.trace_stage(self.stage_id, format!("COMMIT {level} request"));
        }
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_commit.replace(level);
            g.stages[self.stage_id.0].commit_level = level;
        }
        let mut waited = false;
        loop {
            let ready = {
                let g = self.shared.borrow();
                g.commit_satisfied(self.stage_id, level)
            };
            if ready {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_commit = None;
                self.commit_level = level;
                let detail = if waited {
                    format!("COMMIT {level} proceed (after wait)")
                } else {
                    format!("COMMIT {level} proceed")
                };
                g.trace_stage(self.stage_id, detail);
                return Ok(());
            }
            waited = true;
            {
                let g = self.shared.borrow();
                g.trace_stage(self.stage_id, format!("COMMIT {level} wait"));
            }
            suspend(&self.shared, self.stage_id, WaitReason::Commit);
            if self.shared.borrow().aborted {
                return Err(PipeError::Aborted);
            }
        }
    }

    /// Read one record from the selected input stream. `Ok(None)` is end-of-file.
    pub fn read(&mut self) -> PipeResult<Option<Record>> {
        if let Some(rec) = self.delayed.take() {
            {
                let g = self.shared.borrow();
                if g.trace.is_enabled() {
                    let preview = g.trace.preview(&rec);
                    g.trace_stage(
                        self.stage_id,
                        format!(
                            "READ stream={} len={} (delayed){preview}",
                            self.selected_in.0,
                            rec.len()
                        ),
                    );
                }
            }
            let preview = {
                let g = self.shared.borrow();
                g.debug.as_ref().map(|d| d.borrow().preview(&rec))
            };
            if let Some(record) = preview {
                self.debug_boundary(DebugEventKind::ReadTaken {
                    stream: self.selected_in,
                    record,
                });
            }
            if self.shared.borrow().aborted {
                return Err(PipeError::Aborted);
            }
            return Ok(Some(rec));
        }
        loop {
            let outcome = {
                let mut g = self.shared.borrow_mut();
                g.take_input(self.stage_id, self.selected_in)
            };
            match outcome {
                ReadOutcome::Record(r) => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            let preview = g.trace.preview(&r);
                            g.trace_stage(
                                self.stage_id,
                                format!(
                                    "READ stream={} len={}{preview}",
                                    self.selected_in.0,
                                    r.len()
                                ),
                            );
                        }
                    }
                    let rec = {
                        let g = self.shared.borrow();
                        g.debug.as_ref().map(|d| d.borrow().preview(&r))
                    };
                    if let Some(record) = rec {
                        self.debug_boundary(DebugEventKind::ReadTaken {
                            stream: self.selected_in,
                            record,
                        });
                    }
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                    return Ok(Some(r));
                }
                ReadOutcome::Eof => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            g.trace_stage(
                                self.stage_id,
                                format!("READ stream={} EOF", self.selected_in.0),
                            );
                        }
                    }
                    self.debug_boundary(DebugEventKind::ReadEof {
                        stream: self.selected_in,
                    });
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                    return Ok(None);
                }
                ReadOutcome::Severed => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            g.trace_stage(
                                self.stage_id,
                                format!("READ stream={} SEVERED", self.selected_in.0),
                            );
                        }
                    }
                    self.debug_boundary(DebugEventKind::ReadSevered {
                        stream: self.selected_in,
                    });
                    return Err(PipeError::Severed);
                }
                ReadOutcome::Wait => {
                    {
                        let mut g = self.shared.borrow_mut();
                        g.stages[self.stage_id.0].waiting_read = Some(self.selected_in);
                        if g.trace.is_enabled() {
                            g.trace_stage(
                                self.stage_id,
                                format!("READ stream={} wait", self.selected_in.0),
                            );
                        }
                        g.emit_debug(
                            self.stage_id,
                            DebugEventKind::ReadWait {
                                stream: self.selected_in,
                            },
                        );
                    }
                    suspend(&self.shared, self.stage_id, WaitReason::Read);
                    {
                        let mut g = self.shared.borrow_mut();
                        g.stages[self.stage_id.0].waiting_read = None;
                    }
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                }
            }
        }
    }

    /// Read the first record that is ready on any of `streams`.
    ///
    /// Streams are inspected in the given order. `Ok(None)` means every listed
    /// stream is at end-of-file (or is not connected). The stage waits until at
    /// least one stream has a record, EOF, or is severed.
    pub fn read_any(&mut self, streams: &[StreamId]) -> PipeResult<Option<(StreamId, Record)>> {
        if streams.is_empty() {
            return Ok(None);
        }
        if let Some(rec) = self.delayed.take() {
            {
                let g = self.shared.borrow();
                if g.trace.is_enabled() {
                    let preview = g.trace.preview(&rec);
                    g.trace_stage(
                        self.stage_id,
                        format!(
                            "READ stream={} len={} (delayed){preview}",
                            self.selected_in.0,
                            rec.len()
                        ),
                    );
                }
            }
            let preview = {
                let g = self.shared.borrow();
                g.debug.as_ref().map(|d| d.borrow().preview(&rec))
            };
            if let Some(record) = preview {
                self.debug_boundary(DebugEventKind::ReadTaken {
                    stream: self.selected_in,
                    record,
                });
            }
            if self.shared.borrow().aborted {
                return Err(PipeError::Aborted);
            }
            return Ok(Some((self.selected_in, rec)));
        }
        loop {
            let mut waiting = Vec::new();
            let mut all_eof = true;
            for &stream in streams {
                let outcome = {
                    let mut g = self.shared.borrow_mut();
                    g.take_input(self.stage_id, stream)
                };
                match outcome {
                    ReadOutcome::Record(r) => {
                        {
                            let g = self.shared.borrow();
                            if g.trace.is_enabled() {
                                let preview = g.trace.preview(&r);
                                g.trace_stage(
                                    self.stage_id,
                                    format!("READ stream={} len={}{preview}", stream.0, r.len()),
                                );
                            }
                        }
                        let preview = {
                            let g = self.shared.borrow();
                            g.debug.as_ref().map(|d| d.borrow().preview(&r))
                        };
                        if let Some(record) = preview {
                            self.debug_boundary(DebugEventKind::ReadTaken { stream, record });
                        }
                        if self.shared.borrow().aborted {
                            return Err(PipeError::Aborted);
                        }
                        return Ok(Some((stream, r)));
                    }
                    ReadOutcome::Eof => {}
                    ReadOutcome::Severed => {
                        {
                            let g = self.shared.borrow();
                            if g.trace.is_enabled() {
                                g.trace_stage(
                                    self.stage_id,
                                    format!("READ stream={} SEVERED", stream.0),
                                );
                            }
                        }
                        self.debug_boundary(DebugEventKind::ReadSevered { stream });
                        return Err(PipeError::Severed);
                    }
                    ReadOutcome::Wait => {
                        all_eof = false;
                        waiting.push(stream);
                    }
                }
            }
            if all_eof {
                {
                    let g = self.shared.borrow();
                    g.trace_stage(self.stage_id, "READ any EOF");
                }
                self.debug_boundary(DebugEventKind::ReadEof { stream: streams[0] });
                if self.shared.borrow().aborted {
                    return Err(PipeError::Aborted);
                }
                return Ok(None);
            }
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_read_any = waiting.clone();
                g.trace_stage(self.stage_id, "READ any wait");
                let stream = waiting.first().copied().unwrap_or(StreamId::PRIMARY);
                g.emit_debug(self.stage_id, DebugEventKind::ReadWait { stream });
            }
            suspend(&self.shared, self.stage_id, WaitReason::Read);
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_read_any.clear();
            }
            if self.shared.borrow().aborted {
                return Err(PipeError::Aborted);
            }
        }
    }

    /// Wait until any of `streams` has a record, EOF, or is severed.
    ///
    /// Returns immediately if one already can progress. Does not consume.
    pub fn wait_any_input(&mut self, streams: &[StreamId]) -> PipeResult<()> {
        if streams.is_empty() {
            return Ok(());
        }
        {
            let g = self.shared.borrow();
            if streams
                .iter()
                .any(|&stream| g.input_can_progress(self.stage_id, stream))
            {
                return Ok(());
            }
        }
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_read_any = streams.to_vec();
            g.trace_stage(self.stage_id, "WAIT any input");
        }
        suspend(&self.shared, self.stage_id, WaitReason::Read);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_read_any.clear();
        }
        if self.shared.borrow().aborted {
            Err(PipeError::Aborted)
        } else {
            Ok(())
        }
    }

    /// Wait until the selected input can progress or the selected output can
    /// accept a record. Returns immediately if either is already possible.
    pub fn wait_read_or_write(&mut self) -> PipeResult<()> {
        {
            let g = self.shared.borrow();
            let read_ready = g.input_can_progress(self.stage_id, self.selected_in);
            let write_ready = g.output_can_accept(self.stage_id, self.selected_out);
            if read_ready || write_ready {
                return Ok(());
            }
        }
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_read = Some(self.selected_in);
            g.stages[self.stage_id.0].waiting_write = Some(self.selected_out);
            g.trace_stage(
                self.stage_id,
                format!(
                    "WAIT read={} or write={}",
                    self.selected_in.0, self.selected_out.0
                ),
            );
        }
        suspend(&self.shared, self.stage_id, WaitReason::Io);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_read = None;
            g.stages[self.stage_id.0].waiting_write = None;
        }
        if self.shared.borrow().aborted {
            Err(PipeError::Aborted)
        } else {
            Ok(())
        }
    }

    /// Suspend this stage until `deadline`. Other stages keep running.
    ///
    /// DELAY (Author's Edition 1.1.11 p.321) uses this so a time wait does
    /// not freeze the dispatcher. The host thread sleeps only when no other
    /// stage is runnable and at least one stage has a future deadline.
    /// PIPESTOP (p.458) ends the wait via [`Self::stop_external_waits`].
    pub fn wait_until(&mut self, deadline: Instant) -> PipeResult<()> {
        self.wait_deadline(deadline, None).map(|_| ())
    }

    /// Suspend until `deadline`, or until `stream` can progress (record, EOF,
    /// or severed). Returns `Ok(true)` if the input can progress, `Ok(false)`
    /// if the deadline was reached first. Other stages keep running.
    ///
    /// BEAT (Author's Edition 1.1.11 p.271) uses this so a quiet-interval wait
    /// does not freeze the dispatcher or delay an arriving record. The host
    /// thread sleeps only when no other stage is runnable.
    /// PIPESTOP (p.458) ends the wait via [`Self::stop_external_waits`].
    pub fn wait_until_or_input(&mut self, deadline: Instant, stream: StreamId) -> PipeResult<bool> {
        self.wait_deadline(deadline, Some(stream))
    }

    /// Portable stand-in for IBM PIPESTOP posting ECBs (1.1.11 pp.458–459).
    ///
    /// CMS posts every ECB in the pipeline set with completion code X'3F'
    /// and sets an irreversible indication that further waiting for external
    /// events is forbidden. This engine has no CMS ECBs: DELAY/BEAT park
    /// with [`Self::wait_until`] / [`Self::wait_until_or_input`]. This
    /// method sets that indication so those waits return `Err(Aborted)` and
    /// the dispatcher will not sleep on their deadlines. It does **not**
    /// set the network `aborted` flag (p.150: only waiting stages stop; a
    /// running pipeline is not terminated).
    pub fn stop_external_waits(&mut self) {
        {
            let g = self.shared.borrow();
            g.trace_stage(self.stage_id, "STOP external waits");
        }
        self.shared.borrow_mut().external_stop = true;
    }

    fn wait_deadline(&mut self, deadline: Instant, input: Option<StreamId>) -> PipeResult<bool> {
        loop {
            if self.shared.borrow().aborted {
                return Err(PipeError::Aborted);
            }
            if let Some(stream) = input {
                let ready = self
                    .shared
                    .borrow()
                    .input_can_progress(self.stage_id, stream);
                if ready {
                    return Ok(true);
                }
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            if self.shared.borrow().external_stop {
                return Err(PipeError::Aborted);
            }
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_until = Some(deadline);
                if let Some(stream) = input {
                    g.stages[self.stage_id.0].waiting_read = Some(stream);
                }
                let remain = deadline.saturating_duration_since(Instant::now());
                match input {
                    Some(stream) => g.trace_stage(
                        self.stage_id,
                        format!(
                            "WAIT until remaining={}us or input stream={}",
                            remain.as_micros(),
                            stream.0
                        ),
                    ),
                    None => g.trace_stage(
                        self.stage_id,
                        format!("WAIT until remaining={}us", remain.as_micros()),
                    ),
                }
            }
            suspend(&self.shared, self.stage_id, WaitReason::Sleep);
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_until = None;
                if input.is_some() {
                    g.stages[self.stage_id.0].waiting_read = None;
                }
            }
        }
    }

    /// Wait until the selected output can accept a record (slot empty,
    /// severed, or unconnected).
    ///
    /// After a successful [`Self::write`], the record sits in the one-record
    /// slot until the consumer reads it. EOFBACK uses this to learn that the
    /// output record has been consumed before passing it to the nested device
    /// driver (Author's Edition 1.1.11 p.337). Reuses the existing
    /// `waiting_write` wake path; `pick_next` is unchanged.
    pub fn wait_output(&mut self) -> PipeResult<()> {
        if self.output_can_accept(self.selected_out) {
            return Ok(());
        }
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_write = Some(self.selected_out);
            g.trace_stage(
                self.stage_id,
                format!("WAIT output stream={}", self.selected_out.0),
            );
        }
        suspend(&self.shared, self.stage_id, WaitReason::Write);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_write = None;
        }
        if self.shared.borrow().aborted {
            Err(PipeError::Aborted)
        } else {
            Ok(())
        }
    }

    /// Suspend so every other currently-ready stage can run, then resume.
    ///
    /// Used by ELASTIC after the to-do list is empty (1.1.11 p.335).
    pub fn yield_others(&mut self) -> PipeResult<()> {
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_yield = true;
            g.trace_stage(self.stage_id, "YIELD others");
        }
        suspend(&self.shared, self.stage_id, WaitReason::Yield);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_yield = false;
        }
        if self.shared.borrow().aborted {
            Err(PipeError::Aborted)
        } else {
            Ok(())
        }
    }

    /// True while a debug session is stepping one record (GUI Step).
    ///
    /// Network stages drop `PARALLEL` to 1 so each request lines up with a step.
    pub fn debug_stepping(&self) -> bool {
        self.shared
            .borrow()
            .debug
            .as_ref()
            .is_some_and(|d| matches!(d.borrow().policy, crate::debug::DebugPolicy::Step))
    }

    /// Yield while an out-of-process helper has not sent its next command.
    ///
    /// The stage counts as waiting on I/O so `pick_next` does not busy-spin.
    pub fn wait_helper(&mut self) -> PipeResult<()> {
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_helper = true;
            g.trace_stage(self.stage_id, "WAIT helper");
            g.emit_debug(self.stage_id, DebugEventKind::HelperWait);
        }
        crate::stage::wait_helper(&self.shared, self.stage_id);
        {
            let mut g = self.shared.borrow_mut();
            g.stages[self.stage_id.0].waiting_helper = false;
        }
        if self.shared.borrow().aborted {
            Err(PipeError::Aborted)
        } else {
            Ok(())
        }
    }

    /// Write one record to the selected output stream.
    pub fn write(&mut self, record: Record) -> PipeResult<()> {
        loop {
            let outcome = {
                let mut g = self.shared.borrow_mut();
                g.put_output(self.stage_id, self.selected_out, record.clone())
            };
            match outcome {
                WriteOutcome::Accepted => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            let preview = g.trace.preview(&record);
                            g.trace_stage(
                                self.stage_id,
                                format!(
                                    "WRITE stream={} len={}{preview}",
                                    self.selected_out.0,
                                    record.len()
                                ),
                            );
                        }
                    }
                    let preview = {
                        let g = self.shared.borrow();
                        g.debug.as_ref().map(|d| d.borrow().preview(&record))
                    };
                    if let Some(rec) = preview {
                        self.debug_boundary(DebugEventKind::WriteOffered {
                            stream: self.selected_out,
                            record: rec,
                        });
                    }
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                    return Ok(());
                }
                WriteOutcome::Severed => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            g.trace_stage(
                                self.stage_id,
                                format!("WRITE stream={} SEVERED", self.selected_out.0),
                            );
                        }
                    }
                    self.debug_boundary(DebugEventKind::WriteSevered {
                        stream: self.selected_out,
                    });
                    return Err(PipeError::Severed);
                }
                WriteOutcome::NoConnection => {
                    {
                        let g = self.shared.borrow();
                        if g.trace.is_enabled() {
                            let preview = g.trace.preview(&record);
                            g.trace_stage(
                                self.stage_id,
                                format!(
                                    "WRITE stream={} discard (null-ended) len={}{preview}",
                                    self.selected_out.0,
                                    record.len()
                                ),
                            );
                        }
                    }
                    let preview = {
                        let g = self.shared.borrow();
                        g.debug.as_ref().map(|d| d.borrow().preview(&record))
                    };
                    if let Some(rec) = preview {
                        self.debug_boundary(DebugEventKind::WriteDiscard {
                            stream: self.selected_out,
                            record: rec,
                        });
                    }
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                    return Ok(());
                }
                WriteOutcome::Wait => {
                    {
                        let mut g = self.shared.borrow_mut();
                        g.stages[self.stage_id.0].waiting_write = Some(self.selected_out);
                        if g.trace.is_enabled() {
                            g.trace_stage(
                                self.stage_id,
                                format!("WRITE stream={} wait", self.selected_out.0),
                            );
                        }
                        g.emit_debug(
                            self.stage_id,
                            DebugEventKind::WriteWait {
                                stream: self.selected_out,
                            },
                        );
                    }
                    suspend(&self.shared, self.stage_id, WaitReason::Write);
                    {
                        let mut g = self.shared.borrow_mut();
                        g.stages[self.stage_id.0].waiting_write = None;
                    }
                    if self.shared.borrow().aborted {
                        return Err(PipeError::Aborted);
                    }
                }
            }
        }
    }

    /// Delay the just-read record so the next `read` returns it again (CMS DELAY).
    pub fn delay_record(&mut self, record: Record) {
        {
            let g = self.shared.borrow();
            g.trace_stage(self.stage_id, format!("DELAY len={}", record.len()));
        }
        self.delayed = Some(record);
    }

    /// Sever the selected input and/or output connection (CMS SHORT).
    pub fn short(&mut self) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!(
                    "SHORT in={} out={}",
                    self.selected_in.0, self.selected_out.0
                ),
            );
        }
        {
            let mut g = self.shared.borrow_mut();
            g.short_streams(self.stage_id, self.selected_in, self.selected_out);
        }
        self.debug_boundary(DebugEventKind::Short {
            input: self.selected_in,
            output: self.selected_out,
        });
    }

    /// Sever only the selected input stream.
    pub fn short_input(&mut self) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!("SHORT input stream={}", self.selected_in.0),
            );
        }
        {
            let mut g = self.shared.borrow_mut();
            g.short_input(self.stage_id, self.selected_in);
        }
        self.debug_boundary(DebugEventKind::ShortInput {
            stream: self.selected_in,
        });
    }

    /// Wait until the selected output slot is empty (or the stream is gone).
    fn wait_output_drained(&mut self) {
        loop {
            let pending = {
                let g = self.shared.borrow();
                match g
                    .connections
                    .iter()
                    .find(|c| c.writer == self.stage_id && c.writer_stream == self.selected_out)
                {
                    None => false,
                    Some(c) if c.severed => false,
                    Some(c) => c.slot.is_some(),
                }
            };
            if !pending {
                break;
            }
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_write = Some(self.selected_out);
                g.trace_stage(
                    self.stage_id,
                    format!("WRITE stream={} deliver", self.selected_out.0),
                );
                g.emit_debug(
                    self.stage_id,
                    DebugEventKind::WriteDeliver {
                        stream: self.selected_out,
                    },
                );
            }
            suspend(&self.shared, self.stage_id, WaitReason::Write);
            {
                let mut g = self.shared.borrow_mut();
                g.stages[self.stage_id.0].waiting_write = None;
            }
            if self.shared.borrow().aborted {
                break;
            }
        }
    }

    /// Sever the selected output after any in-flight record has been consumed.
    ///
    /// `short_output` drops a record still sitting in the connection slot.
    /// This waits until that slot is empty, then severs. The consumer's next
    /// `read` is `PipeError::Severed`, not end-of-file.
    pub fn sever_output(&mut self) {
        self.wait_output_drained();
        self.short_output();
    }

    /// Present end-of-file on the selected output without SHORT.
    ///
    /// Waits until any in-flight record is consumed, then marks the producer
    /// done. The consumer's next `read` is `Ok(None)`. Use this when a stage
    /// has finished copying to one stream and still has work on another
    /// (COUNT with a connected secondary, p.306): BUFFER/SORT after the copy
    /// stream must see EOF, not a severed error that would drop their buffer.
    pub fn close_output(&mut self) {
        self.wait_output_drained();
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!("EOF output stream={}", self.selected_out.0),
            );
        }
        let mut g = self.shared.borrow_mut();
        g.close_output(self.stage_id, self.selected_out);
    }

    /// Sever only the selected output stream.
    pub fn short_output(&mut self) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!("SHORT output stream={}", self.selected_out.0),
            );
        }
        {
            let mut g = self.shared.borrow_mut();
            g.short_output(self.stage_id, self.selected_out);
        }
        self.debug_boundary(DebugEventKind::ShortOutput {
            stream: self.selected_out,
        });
    }

    /// Add a sibling stage to the running dispatcher (ADDPIPE-like).
    ///
    /// The new stage is started before the next scheduling decision. Used by
    /// IF, NOT, and CASEI to install a nested stage into the current set
    /// (Author's Edition 1.1.11 pp.390, 441, 285) so records are not buffered.
    pub fn spawn_stage(&mut self, name: impl Into<String>, entry: StageFn) -> StageId {
        let name = name.into();
        let group = self.shared.borrow().stages[self.stage_id.0].commit_group;
        let id = {
            let mut g = self.shared.borrow_mut();
            let id = g.spawn_stage(name.clone(), entry);
            g.stages[id.0].commit_group = group;
            id
        };
        {
            let g = self.shared.borrow();
            g.trace_stage(self.stage_id, format!("SPAWN {} as stage[{}]", name, id.0));
        }
        id
    }

    /// Connect two stages in the running dispatcher.
    pub fn connect_streams(
        &mut self,
        writer: StageId,
        writer_stream: StreamId,
        reader: StageId,
        reader_stream: StreamId,
    ) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!(
                    "CONNECT {}/{} -> {}/{}",
                    writer.0, writer_stream.0, reader.0, reader_stream.0
                ),
            );
        }
        let mut g = self.shared.borrow_mut();
        g.connect_runtime(writer, writer_stream, reader, reader_stream);
    }

    /// Move this stage's input connection for `stream` onto `new_reader`.
    ///
    /// The one-record slot is kept, so an in-flight record is not delayed.
    pub fn retarget_input(&mut self, stream: StreamId, new_reader: StageId, new_stream: StreamId) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!(
                    "RETARGET input {} -> {}/{}",
                    stream.0, new_reader.0, new_stream.0
                ),
            );
        }
        let mut g = self.shared.borrow_mut();
        g.retarget_reader(self.stage_id, stream, new_reader, new_stream);
    }

    /// Move this stage's output connection for `stream` onto `new_writer`.
    pub fn retarget_output(&mut self, stream: StreamId, new_writer: StageId, new_stream: StreamId) {
        {
            let g = self.shared.borrow();
            g.trace_stage(
                self.stage_id,
                format!(
                    "RETARGET output {} -> {}/{}",
                    stream.0, new_writer.0, new_stream.0
                ),
            );
        }
        let mut g = self.shared.borrow_mut();
        g.retarget_writer(self.stage_id, stream, new_writer, new_stream);
    }

    /// Run a nested pipeline specification connected to this stage (CMS CALLPIPE).
    ///
    /// `connectors` lists loans of this stage's live streams onto nested
    /// stages. Records flow one at a time; the caller waits until the nested
    /// stages end, then the loans are restored.
    pub fn callpipe(
        &mut self,
        build: impl FnOnce(&mut crate::dispatcher::PipelineBuilder),
        connectors: CallPipeConnectors,
    ) -> PipeResult<()> {
        crate::dispatcher::run_callpipe(self, build, connectors)
    }

    /// Add a nested pipeline to the running set (CMS ADDPIPE).
    ///
    /// Uses the same spawn primitive as CALLPIPE, but does not wait and does
    /// not restore. Connectors insert the nested pipeline on the path
    /// (insert-between) so this stage keeps reading and writing.
    pub fn addpipe(
        &mut self,
        build: impl FnOnce(&mut crate::dispatcher::PipelineBuilder),
        connectors: AddPipeConnectors,
    ) -> PipeResult<()> {
        crate::dispatcher::run_addpipe(self, build, connectors)
    }

    /// Mark this stage (and the pipeline) as failed without unwinding.
    ///
    /// When this stage has a spec origin, CMS messages 3/4 and 1 are appended
    /// (Author's Edition 1.1.11 default MSGLEVEL). Nested CALLPIPE errors that
    /// already carry those lines are left unchanged so the nested position wins.
    pub fn fail(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        let err = {
            let g = self.shared.borrow();
            match &g.stages[self.stage_id.0].origin {
                Some(origin) => PipeError::stage(msg).with_origin(origin.clone()),
                None => PipeError::stage(msg),
            }
        };
        let mut g = self.shared.borrow_mut();
        g.stages[self.stage_id.0].error = Some(err);
        g.aborted = true;
    }

    /// Issue a pipeline message (MESSAGE subcommand, p.647).
    ///
    /// Without an interceptor this writes to stderr. RUNPIPE installs a sink so
    /// the text is written to its primary output instead of the terminal (p.481).
    pub fn issue_pipeline_message(&mut self, text: impl AsRef<str>) {
        issue_pipeline_message(text);
    }

    /// Set this stage's CMS return code (Author's Edition 1.1.11 p.258 AGGRC).
    ///
    /// A nonzero code does not abort the pipeline. After every stage ends,
    /// the dispatcher aggregates stage return codes (most negative, else
    /// largest; pp.39, 219).
    pub fn set_return_code(&mut self, rc: i32) {
        {
            let g = self.shared.borrow();
            g.trace_stage(self.stage_id, format!("RC {rc}"));
        }
        self.shared.borrow_mut().stages[self.stage_id.0].return_code = rc;
    }

    /// Convenience: write a UTF-8 string as a record.
    pub fn write_str(&mut self, s: &str) -> PipeResult<()> {
        self.write(Record::from(s))
    }

    /// Read all remaining records into a buffer (for stages like SORT/BUFFER).
    ///
    /// End-of-file and a producer SHORT after the slot is empty both mean
    /// there are no more records. BUFFER/SORT must keep what they already
    /// read; treating SHORT as an error would drop the buffer.
    pub fn read_all(&mut self) -> PipeResult<Vec<Record>> {
        let mut out = Vec::new();
        loop {
            match self.read() {
                Ok(Some(r)) => out.push(r),
                Ok(None) | Err(PipeError::Severed) => return Ok(out),
                Err(e) => return Err(e),
            }
        }
    }
}

#[derive(Debug)]
pub(crate) enum ReadOutcome {
    Record(Record),
    Eof,
    Severed,
    Wait,
}

#[derive(Debug)]
pub(crate) enum WriteOutcome {
    Accepted,
    Severed,
    NoConnection,
    Wait,
}
