//! Native desktop GUI for Portable Pipelines.
//!
//! The window talks to a dedicated worker thread that owns `DebugSession`.
//! Opening a file or drawing the graph does not run the pipeline.

#[cfg(test)]
mod accesskit_layout;
pub mod app;
pub mod dock;
pub mod document;
pub mod edit;
pub mod field_hints;
pub mod files;
pub mod graph;
pub mod history;
pub mod hover;
pub mod ids;
pub mod inspector;
pub mod mermaid;
pub mod model;
pub mod preview;
pub mod renderer;
pub mod scripts;
pub mod serialize;
pub mod settings;
pub mod sheet;
pub mod symbols;
pub mod theme;
pub mod warnings;
pub mod worker;

pub use app::{GuiApp, LaunchCfg};
pub use document::{DocumentError, PipeDocument};
pub use graph::{layout, LayoutDirection};
pub use model::GuiModel;
pub use renderer::{GuiRenderer, ENV_RENDERER};

use crate::dock::DockPreset;
use crate::settings::ShowRecords;
use std::path::PathBuf;

/// Command-line arguments for `pipe-gui`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiArgs {
    pub file: Option<PathBuf>,
    pub spec: Option<String>,
    pub cwd: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub screenshot_frames: u32,
    pub auto_run: bool,
    pub auto_step: bool,
    pub quit_after_ms: Option<u64>,
    pub show_unsaved: bool,
    pub show_script: bool,
    pub select_verb: Option<String>,
    pub select_edge: Option<usize>,
    pub orthogonal: Option<bool>,
    pub renderer: Option<GuiRenderer>,
    pub show_records: Option<ShowRecords>,
    pub hover_verb: Option<String>,
    /// Screenshot aid: seed record-grid column widths in pixels.
    pub col_widths: Option<Vec<u32>>,
    /// Screenshot aid: replace Source after the first layout so a parse error
    /// can sit on top of the last valid graph.
    pub edit_to: Option<String>,
    /// Screenshot aid: hold a palette stage over the graph (does not drop).
    pub drag_verb: Option<String>,
    /// Screenshot aid: where `--drag-verb` hovers (`port`, `edge`, or `canvas`).
    pub drag_target: Option<String>,
    /// Screenshot aid: actually drop `--drag-verb` instead of holding a ghost.
    pub apply_place: bool,
    /// Screenshot aid: actually connect `--wire-from` to `--wire-to`.
    pub apply_wire: bool,
    /// Screenshot aid: undo the last graph edit after other screenshot aids.
    pub undo_once: bool,
    /// Screenshot aid: delete this verb after the first layout.
    pub delete_verb: Option<String>,
    /// Screenshot aid: hold a wire from `verb:out:N`.
    pub wire_from: Option<String>,
    /// Screenshot aid: hold a wire to `verb:in:N`.
    pub wire_to: Option<String>,
    /// Screenshot aid: light this connection point as if hovered.
    pub hover_port: Option<String>,
    /// Screenshot aid: drop `--drag-verb` on `verb:out:N` / `verb:in:N`.
    pub place_on: Option<String>,
    /// Screenshot aid: Horizontal or Vertical Auto layout.
    pub layout: Option<LayoutDirection>,
    /// Screenshot aid: drop these verbs in order onto each previous output.
    pub drop_verbs: Option<Vec<String>>,
    /// Override the My scripts folder for this session.
    pub scripts_folder: Option<PathBuf>,
    /// Screenshot aid: force a pane arrangement.
    pub dock_preset: DockPreset,
}

pub fn parse_gui_args(args: &[String]) -> Result<GuiArgs, String> {
    let mut out = GuiArgs {
        screenshot_frames: 12,
        ..GuiArgs::default()
    };
    let mut i = 0;
    let mut positional = Vec::new();
    while i < args.len() {
        match args[i].as_str() {
            "--spec" => {
                i += 1;
                let spec = args.get(i).ok_or("--spec requires text")?.clone();
                out.spec = Some(spec);
            }
            "--cwd" => {
                i += 1;
                let cwd = args.get(i).ok_or("--cwd requires a path")?;
                out.cwd = Some(PathBuf::from(cwd));
            }
            "--screenshot" => {
                i += 1;
                let p = args.get(i).ok_or("--screenshot requires a path")?;
                out.screenshot = Some(PathBuf::from(p));
            }
            "--screenshot-frames" => {
                i += 1;
                let n = args.get(i).ok_or("--screenshot-frames requires a number")?;
                out.screenshot_frames = n.parse().map_err(|_| "invalid --screenshot-frames")?;
            }
            "--auto-run" => {
                out.auto_run = true;
            }
            "--auto-step" => {
                out.auto_step = true;
            }
            "--show-unsaved" => {
                out.show_unsaved = true;
            }
            "--show-script" => {
                out.show_script = true;
            }
            "--select-verb" => {
                i += 1;
                let v = args.get(i).ok_or("--select-verb requires a name")?;
                out.select_verb = Some(v.clone());
            }
            "--select-edge" => {
                i += 1;
                let n = args.get(i).ok_or("--select-edge requires an index")?;
                out.select_edge = Some(n.parse().map_err(|_| "invalid --select-edge")?);
            }
            "--edges" => {
                i += 1;
                match args.get(i).map(|s| s.as_str()) {
                    Some("orthogonal") | Some("right-angle") => out.orthogonal = Some(true),
                    Some("direct") | Some("angular") => out.orthogonal = Some(false),
                    Some(other) => {
                        return Err(format!(
                            "--edges expected orthogonal or direct, got {other}"
                        ));
                    }
                    None => return Err("--edges requires orthogonal or direct".into()),
                }
            }
            "--show-records" => {
                i += 1;
                let v = args.get(i).ok_or("--show-records requires pane or graph")?;
                out.show_records =
                    Some(ShowRecords::parse(v).ok_or_else(|| {
                        format!("--show-records expected pane or graph, got {v}")
                    })?);
            }
            "--hover-verb" => {
                i += 1;
                let v = args.get(i).ok_or("--hover-verb requires a name")?;
                out.hover_verb = Some(v.clone());
            }
            "--col-widths" => {
                i += 1;
                let v = args.get(i).ok_or("--col-widths requires a list")?;
                out.col_widths = Some(parse_col_width_list(v)?);
            }
            "--edit-to" => {
                i += 1;
                let spec = args.get(i).ok_or("--edit-to requires text")?.clone();
                out.edit_to = Some(spec);
            }
            "--drag-verb" => {
                i += 1;
                let v = args.get(i).ok_or("--drag-verb requires a name")?;
                out.drag_verb = Some(v.clone());
            }
            "--drag-target" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--drag-target requires port, edge, or canvas")?;
                if crate::edit::DragTargetKind::parse(v).is_none() {
                    return Err(format!(
                        "--drag-target expected port, edge, or canvas, got {v}"
                    ));
                }
                out.drag_target = Some(v.clone());
            }
            "--apply-place" => {
                out.apply_place = true;
            }
            "--apply-wire" => {
                out.apply_wire = true;
            }
            "--undo-once" => {
                out.undo_once = true;
            }
            "--delete-verb" => {
                i += 1;
                let v = args.get(i).ok_or("--delete-verb requires a name")?;
                out.delete_verb = Some(v.clone());
            }
            "--wire-from" => {
                i += 1;
                let v = args.get(i).ok_or("--wire-from requires verb:out:N")?;
                if crate::edit::parse_wire_end(v).is_none() {
                    return Err(format!("--wire-from expected verb:out:N, got {v}"));
                }
                out.wire_from = Some(v.clone());
            }
            "--wire-to" => {
                i += 1;
                let v = args.get(i).ok_or("--wire-to requires verb:in:N")?;
                if crate::edit::parse_wire_end(v).is_none() {
                    return Err(format!("--wire-to expected verb:in:N, got {v}"));
                }
                out.wire_to = Some(v.clone());
            }
            "--hover-port" => {
                i += 1;
                let v = args.get(i).ok_or("--hover-port requires verb:out:N")?;
                if crate::edit::parse_wire_end(v).is_none() {
                    return Err(format!("--hover-port expected verb:out:N, got {v}"));
                }
                out.hover_port = Some(v.clone());
            }
            "--place-on" => {
                i += 1;
                let v = args.get(i).ok_or("--place-on requires verb:out:N")?;
                if crate::edit::parse_wire_end(v).is_none() {
                    return Err(format!("--place-on expected verb:out:N, got {v}"));
                }
                out.place_on = Some(v.clone());
            }
            "--layout" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--layout requires horizontal or vertical")?;
                out.layout =
                    Some(LayoutDirection::parse(v).ok_or_else(|| {
                        format!("--layout expected horizontal or vertical, got {v}")
                    })?);
            }
            "--drop-verbs" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--drop-verbs requires a comma-separated list")?;
                let verbs: Vec<String> = v
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if verbs.len() < 2 {
                    return Err("--drop-verbs needs at least two stage names".into());
                }
                out.drop_verbs = Some(verbs);
            }
            "--quit-after-ms" => {
                i += 1;
                let n = args.get(i).ok_or("--quit-after-ms requires a number")?;
                out.quit_after_ms = Some(n.parse().map_err(|_| "invalid --quit-after-ms")?);
            }
            "--renderer" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--renderer requires auto, wgpu, or glow")?;
                out.renderer = Some(GuiRenderer::parse(v)?);
            }
            s if s.starts_with("--renderer=") => {
                let v = s.strip_prefix("--renderer=").unwrap();
                out.renderer = Some(GuiRenderer::parse(v)?);
            }
            "--pane-layout" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--pane-layout requires default or rearranged")?;
                out.dock_preset = DockPreset::parse(v).ok_or_else(|| {
                    format!("--pane-layout expected default or rearranged, got {v}")
                })?;
            }
            "--scripts-folder" => {
                i += 1;
                let p = args.get(i).ok_or("--scripts-folder requires a path")?;
                out.scripts_folder = Some(PathBuf::from(p));
            }
            s if s.starts_with("--scripts-folder=") => {
                let p = s.strip_prefix("--scripts-folder=").unwrap();
                if p.is_empty() {
                    return Err("--scripts-folder requires a path".into());
                }
                out.scripts_folder = Some(PathBuf::from(p));
            }
            "--help" | "-h" => {
                return Err(usage().into());
            }
            s if s.starts_with('-') => {
                return Err(format!("unknown option {s}\n{}", usage()));
            }
            _ => positional.push(args[i].clone()),
        }
        i += 1;
    }
    if positional.len() > 1 {
        return Err("pass one file, or use --spec for joined text".into());
    }
    if let Some(p) = positional.pop() {
        out.file = Some(PathBuf::from(p));
    }
    Ok(out)
}

pub fn usage() -> String {
    "pipe-gui [FILE] [--spec TEXT] [--cwd DIR] [--screenshot PNG]\n\
     [--auto-run] [--quit-after-ms N] [--renderer auto|wgpu|glow]\n\
     [--scripts-folder PATH]\n\
     Native GUI. Does not run a pipeline until you press Run.\n\
     CONSOLE stdin is refused so the window cannot block on a hidden terminal.\n\
     --renderer auto (default) tries Direct3D/Vulkan/Metal (wgpu) then OpenGL (glow).\n\
     PIPE_GUI_RENDERER=auto|wgpu|glow is the same override; --renderer wins.\n\
     --scripts-folder PATH lists that folder under My REXX and Python stages for this session.\n\
     --auto-run, --auto-step, and --quit-after-ms are for tests: they still abort on Quit.\n\
     --show-unsaved, --show-script, --select-verb NAME, --select-edge N, --edges orthogonal|direct,\n\
     --show-records pane|graph, --hover-verb NAME, --col-widths W,W,…, --edit-to TEXT,\n\
     --drag-verb NAME, --drag-target port|edge|canvas, --apply-place, --apply-wire, --undo-once, --delete-verb NAME,\n\
     --wire-from verb:out:N, --wire-to verb:in:N, --hover-port verb:out:N, --place-on verb:out:N, --layout horizontal|vertical,\n\
     --drop-verbs a,b,c, and --pane-layout default|rearranged are screenshot/test aids."
        .into()
}

pub fn parse_col_width_list(s: &str) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let n: u32 = part
            .parse()
            .map_err(|_| format!("invalid --col-widths value {part}"))?;
        if n == 0 {
            return Err("invalid --col-widths value 0".into());
        }
        out.push(n);
    }
    if out.is_empty() {
        return Err("--col-widths requires at least one width".into());
    }
    Ok(out)
}

/// Print a launch/shutdown error where a human can see it.
///
/// `pipe-gui` is a Windows-subsystem app, so `eprintln` is silent unless this
/// process attached to the parent `pipe --gui` console. `CONOUT$` is a second
/// try on Windows after `AttachConsole`.
pub fn report_error(msg: &str) {
    eprintln!("{msg}");
    let _ = std::io::Write::flush(&mut std::io::stderr());
    #[cfg(windows)]
    {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open("CONOUT$") {
            let _ = writeln!(f, "{msg}");
            let _ = f.flush();
        }
    }
}

#[cfg(test)]
mod arg_tests {
    use super::*;

    #[test]
    fn file_with_spaces_is_one_path() {
        let args = vec!["docs/my file.pipe".into()];
        let g = parse_gui_args(&args).unwrap();
        assert_eq!(g.file.unwrap().to_string_lossy(), "docs/my file.pipe");
        assert!(g.spec.is_none());
    }

    #[test]
    fn spec_flag() {
        let args = vec!["--spec".into(), "literal hello| hole".into()];
        let g = parse_gui_args(&args).unwrap();
        assert_eq!(g.spec.as_deref(), Some("literal hello| hole"));
    }

    #[test]
    fn auto_run_and_quit_after_ms() {
        let args = vec![
            "--spec".into(),
            "literal hello| hole".into(),
            "--auto-run".into(),
            "--quit-after-ms".into(),
            "250".into(),
        ];
        let g = parse_gui_args(&args).unwrap();
        assert!(g.auto_run);
        assert_eq!(g.quit_after_ms, Some(250));
    }

    #[test]
    fn screenshot_aids() {
        let g = parse_gui_args(&[
            "--show-unsaved".into(),
            "--show-script".into(),
            "--select-verb".into(),
            "LOCATE".into(),
            "--select-edge".into(),
            "0".into(),
            "--auto-step".into(),
            "--edges".into(),
            "direct".into(),
            "--show-records".into(),
            "graph".into(),
            "--hover-verb".into(),
            "LOCATE".into(),
            "--col-widths".into(),
            "52,240,72".into(),
            "--edit-to".into(),
            "(ENDCHAR".into(),
            "--drag-verb".into(),
            "LOCATE".into(),
            "--drag-target".into(),
            "port".into(),
            "--apply-place".into(),
            "--apply-wire".into(),
            "--undo-once".into(),
            "--delete-verb".into(),
            "LOCATE".into(),
            "--wire-from".into(),
            "locate:out:1".into(),
            "--wire-to".into(),
            "hole:in:0".into(),
            "--hover-port".into(),
            "locate:out:1".into(),
            "--place-on".into(),
            "locate:out:1".into(),
            "--layout".into(),
            "vertical".into(),
            "--drop-verbs".into(),
            "literal,duplicate,locate".into(),
        ])
        .unwrap();
        assert!(g.show_unsaved);
        assert!(g.show_script);
        assert_eq!(g.select_verb.as_deref(), Some("LOCATE"));
        assert_eq!(g.select_edge, Some(0));
        assert!(g.auto_step);
        assert_eq!(g.orthogonal, Some(false));
        assert_eq!(g.show_records, Some(ShowRecords::Graph));
        assert_eq!(g.hover_verb.as_deref(), Some("LOCATE"));
        assert_eq!(g.col_widths.as_deref(), Some(&[52, 240, 72][..]));
        assert_eq!(g.edit_to.as_deref(), Some("(ENDCHAR"));
        assert_eq!(g.drag_verb.as_deref(), Some("LOCATE"));
        assert_eq!(g.drag_target.as_deref(), Some("port"));
        assert!(g.apply_place);
        assert!(g.apply_wire);
        assert!(g.undo_once);
        assert_eq!(g.delete_verb.as_deref(), Some("LOCATE"));
        assert_eq!(g.wire_from.as_deref(), Some("locate:out:1"));
        assert_eq!(g.wire_to.as_deref(), Some("hole:in:0"));
        assert_eq!(g.hover_port.as_deref(), Some("locate:out:1"));
        assert_eq!(g.place_on.as_deref(), Some("locate:out:1"));
        assert_eq!(g.layout, Some(LayoutDirection::Vertical));
        assert_eq!(
            g.drop_verbs.as_deref(),
            Some(&["literal".into(), "duplicate".into(), "locate".into()][..])
        );
        assert_eq!(g.dock_preset, DockPreset::SavedOrDefault);
    }

    #[test]
    fn pane_layout_flag() {
        let g = parse_gui_args(&["--pane-layout".into(), "rearranged".into()]).unwrap();
        assert_eq!(g.dock_preset, DockPreset::Rearranged);
        let err = parse_gui_args(&["--pane-layout".into(), "lanes".into()]).unwrap_err();
        assert!(err.contains("default or rearranged"), "{err}");
        assert!(!err.to_lowercase().contains("debugger"));
    }

    #[test]
    fn col_widths_parse_rejects_junk() {
        assert_eq!(parse_col_width_list("52, 240").unwrap(), vec![52, 240]);
        let err = parse_gui_args(&["--col-widths".into(), "lane".into()]).unwrap_err();
        assert!(err.contains("invalid --col-widths"), "{err}");
        assert!(!err.to_lowercase().contains("debugger"));
    }

    #[test]
    fn show_records_defaults_unset_so_persisted_choice_wins() {
        let g = parse_gui_args(&["--spec".into(), "literal a| hole".into()]).unwrap();
        assert_eq!(g.show_records, None);
        assert_eq!(ShowRecords::default(), ShowRecords::Pane);
        let pane = parse_gui_args(&["--show-records".into(), "pane".into()]).unwrap();
        assert_eq!(pane.show_records, Some(ShowRecords::Pane));
        let err = parse_gui_args(&["--show-records".into(), "lanes".into()]).unwrap_err();
        assert!(err.contains("pane or graph"), "{err}");
        assert!(!err.to_lowercase().contains("debugger"));
    }

    #[test]
    fn usage_does_not_call_it_a_debugger() {
        let u = usage();
        assert!(!u.to_lowercase().contains("debugger"), "{u}");
        assert!(u.contains("Native GUI"), "{u}");
        assert!(u.contains("--renderer auto|wgpu|glow"), "{u}");
        assert!(u.contains("PIPE_GUI_RENDERER"), "{u}");
    }

    #[test]
    fn renderer_flag_and_equals() {
        let g = parse_gui_args(&["--renderer".into(), "wgpu".into()]).unwrap();
        assert_eq!(g.renderer, Some(GuiRenderer::Wgpu));
        let g = parse_gui_args(&["--renderer=glow".into()]).unwrap();
        assert_eq!(g.renderer, Some(GuiRenderer::Glow));
        let err = parse_gui_args(&["--renderer".into(), "dx12".into()]).unwrap_err();
        assert!(err.contains("auto, wgpu, or glow"), "{err}");
    }

    #[test]
    fn scripts_folder_flag_and_equals() {
        let g = parse_gui_args(&["--scripts-folder".into(), "/tmp/my-scripts".into()]).unwrap();
        assert_eq!(
            g.scripts_folder.as_deref(),
            Some(std::path::Path::new("/tmp/my-scripts"))
        );
        let g = parse_gui_args(&["--scripts-folder=/tmp/other".into()]).unwrap();
        assert_eq!(
            g.scripts_folder.as_deref(),
            Some(std::path::Path::new("/tmp/other"))
        );
        let err = parse_gui_args(&["--scripts-folder".into()]).unwrap_err();
        assert!(err.contains("--scripts-folder requires a path"), "{err}");
        let u = usage();
        assert!(u.contains("--scripts-folder PATH"), "{u}");
        assert!(!u.to_lowercase().contains("debugger"), "{u}");
    }
}
