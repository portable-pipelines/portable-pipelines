//! Palette paths for user REXX and Python stages run through the worker.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use pipe_core::SessionStatus;
use pipe_gui::model::GuiModel;
use pipe_gui::scripts::{scan_folder, source_verb};
use pipe_gui::worker::{SessionWorker, WorkerCmd, WorkerEvent};

fn lock_cwd() -> MutexGuard<'static, ()> {
    static M: Mutex<()> = Mutex::new(());
    M.lock().unwrap_or_else(|e| e.into_inner())
}

fn unique_root() -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("pipe-gui-my-scripts-{}-{}", std::process::id(), n));
    fs::create_dir_all(&p).unwrap();
    p
}

fn wait_events(
    w: &SessionWorker,
    timeout: Duration,
    pred: impl Fn(&[WorkerEvent]) -> bool,
) -> Vec<WorkerEvent> {
    let start = Instant::now();
    let mut all = Vec::new();
    while start.elapsed() < timeout {
        all.extend(w.try_recv());
        if pred(&all) {
            return all;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("timeout waiting for worker events: {all:?}");
}

fn last_status(evs: &[WorkerEvent]) -> Option<SessionStatus> {
    evs.iter().rev().find_map(|e| match e {
        WorkerEvent::Snapshot(s) => Some(s.status.clone()),
        _ => None,
    })
}

fn console_lines(evs: &[WorkerEvent]) -> Vec<String> {
    evs.iter()
        .filter_map(|e| match e {
            WorkerEvent::Console(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn errors(evs: &[WorkerEvent]) -> Vec<String> {
    evs.iter()
        .filter_map(|e| match e {
            WorkerEvent::Error(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn write_upper_scripts(scripts: &Path) {
    fs::create_dir_all(scripts).unwrap();
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    fs::copy(examples.join("upper.py"), scripts.join("upper.py")).unwrap();
    fs::copy(examples.join("upper.rexx"), scripts.join("upper.rexx")).unwrap();
}

fn place_and_run(work: &Path, scripts: &Path, file_name: &str) {
    let path = scripts.join(file_name);
    let verb = source_verb(work, &path).unwrap_or_else(|e| panic!("{file_name}: {e}"));
    let mut m = GuiModel::new(work.to_path_buf());
    m.place_from_palette("LITERAL", pipe_gui::edit::DropTarget::Canvas, None)
        .unwrap();
    m.patch_operands(0, "hello").unwrap();
    m.place_from_palette(
        &verb,
        pipe_gui::edit::DropTarget::Port {
            node_index: 0,
            output: true,
            stream: 0,
        },
        None,
    )
    .unwrap();
    let script = m
        .topology
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .position(|n| n.verb == verb)
        .unwrap_or_else(|| panic!("missing {verb} in {}", m.document.text));
    m.place_from_palette(
        "CONSOLE",
        pipe_gui::edit::DropTarget::Port {
            node_index: script,
            output: true,
            stream: 0,
        },
        None,
    )
    .unwrap();
    assert!(
        m.document.text.contains(&verb),
        "Source should keep the palette path: {}",
        m.document.text
    );

    let w = SessionWorker::start();
    w.send(WorkerCmd::Prepare {
        spec: m.document.text.clone(),
        cwd: work.to_path_buf(),
    });
    w.send(WorkerCmd::Run);
    let evs = wait_events(&w, Duration::from_secs(20), |evs| {
        matches!(
            last_status(evs),
            Some(SessionStatus::Ended { .. }) | Some(SessionStatus::Failed(_))
        )
    });
    assert!(
        matches!(last_status(&evs), Some(SessionStatus::Ended { rc: 0 })),
        "run failed for {file_name}: errors={:?} spec={} evs={evs:?}",
        errors(&evs),
        m.document.text
    );
    let lines: Vec<String> = console_lines(&evs)
        .into_iter()
        .map(|s| s.trim().to_string())
        .collect();
    assert_eq!(
        lines,
        vec!["HELLO".to_string()],
        "expected upper-cased record for {file_name}; spec={}",
        m.document.text
    );
}

#[test]
fn palette_python_and_rexx_run_from_sibling_folder() {
    let _cwd = lock_cwd();
    let root = unique_root();
    let work = root.join("work");
    let scripts = root.join("scripts");
    fs::create_dir_all(&work).unwrap();
    write_upper_scripts(&scripts);
    let scanned = scan_folder(&scripts);
    assert!(scanned.iter().any(|e| e.file_name == "upper.py"));
    assert!(scanned.iter().any(|e| e.file_name == "upper.rexx"));
    place_and_run(&work, &scripts, "upper.py");
    place_and_run(&work, &scripts, "upper.rexx");
    let _ = fs::remove_dir_all(&root);
}
