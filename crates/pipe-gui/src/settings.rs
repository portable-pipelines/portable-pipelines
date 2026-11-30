//! Remember GUI choices between sessions.
//!
//! Stored as a small JSON file (`gui.json`) in the per-user config
//! directory. Extra keys are kept so later fields (panel layout) can
//! be added without breaking older files. Restart / Run again / Step
//! again do not touch this file.
//!
//! | OS | Path |
//! |---|---|
//! | Windows | `%APPDATA%\portable-pipelines\gui.json` |
//! | macOS | `~/Library/Application Support/portable-pipelines/gui.json` |
//! | Linux | `$XDG_CONFIG_HOME/portable-pipelines/gui.json`, else `~/.config/portable-pipelines/gui.json` |

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::graph::LayoutDirection;

/// Where record grids appear for a hovered stage or connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowRecords {
    /// Short peek on hover; grids live in the Records pane (default).
    #[default]
    Pane,
    /// Full hover card with record grids on the graph.
    Graph,
}

impl ShowRecords {
    pub const STORAGE_KEY: &'static str = "show_records";
    pub const COLUMN_WIDTHS_KEY: &'static str = "column_widths";
    pub const GRID_FRAMES_KEY: &'static str = "grid_frames";
    /// Slim Records strip when grids live on the hover card.
    pub const ON_GRAPH_PANE_HINT: &'static str =
        "Records show on the graph. Switch Show records to In Records pane to see them here.";

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pane => "pane",
            Self::Graph => "graph",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pane => "In Records pane",
            Self::Graph => "On the graph",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "pane" | "records-pane" | "in-records-pane" | "in records pane" => Some(Self::Pane),
            "graph" | "on-the-graph" | "on the graph" => Some(Self::Graph),
            _ => None,
        }
    }

    /// True when hover shows the record grids on the graph.
    pub fn grids_on_graph(self) -> bool {
        matches!(self, Self::Graph)
    }

    /// True when the bottom Records pane shows record grids.
    pub fn pane_shows_grids(self) -> bool {
        matches!(self, Self::Pane)
    }

    /// Which Records chrome to draw for this mode and Hide/Show state.
    pub fn chrome(self, inspector_open: bool) -> RecordsChrome {
        match self {
            Self::Pane if inspector_open => RecordsChrome::Grids,
            Self::Pane => RecordsChrome::Collapsed,
            Self::Graph => RecordsChrome::OnGraphHint,
        }
    }
}

/// Bottom Records chrome. Grids never share the pane with On the graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordsChrome {
    /// Resizable pane with record grids (Show records = In Records pane).
    Grids,
    /// User hid the pane; a slim Show bar remains.
    Collapsed,
    /// Slim hint: grids live on the hover card.
    OnGraphHint,
}

pub const ON_GRAPH_RECORDS_HEIGHT: f32 = 40.0;

pub const LAYOUT_KEY: &str = "layout";
pub const LAST_FOLDER_KEY: &str = "last_folder";
pub const SCRIPTS_FOLDER_KEY: &str = "scripts_folder";
pub const PANE_LAYOUT_KEY: &str = "pane_layout";

/// Display settings remembered between launches. Unknown JSON keys stay
/// on disk when any field is saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuiPrefs {
    pub show_records: ShowRecords,
    pub layout: LayoutDirection,
    pub last_folder: Option<PathBuf>,
    pub scripts_folder: Option<PathBuf>,
    /// Dock tree, sizes, and pin/auto-hide state. Invalid objects are kept
    /// on disk and ignored at load.
    pub pane_layout: Option<serde_json::Value>,
}

impl GuiPrefs {
    pub fn load() -> Self {
        load_prefs_from_path(&config_path())
    }

    pub fn save(&self) -> Result<(), String> {
        save_prefs_to_path(&config_path(), self)
    }
}

/// Parent directory of a `.pipe` path. A bare filename uses the process cwd.
pub fn folder_of_pipe(path: &Path) -> Option<PathBuf> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => Some(dir.to_path_buf()),
        Some(_) | None => std::env::current_dir().ok(),
    }
}

/// Config path. `PIPE_GUI_CONFIG` overrides for tests.
pub fn config_path() -> PathBuf {
    if let Some(p) = std::env::var_os("PIPE_GUI_CONFIG") {
        return PathBuf::from(p);
    }
    platform_config_dir().join("gui.json")
}

fn platform_config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("portable-pipelines");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("portable-pipelines");
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("portable-pipelines");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".config")
            .join("portable-pipelines");
    }
    PathBuf::from("portable-pipelines")
}

pub fn load_from_path(path: &Path) -> ShowRecords {
    load_prefs_from_path(path).show_records
}

pub fn load_persisted() -> ShowRecords {
    load_from_path(&config_path())
}

pub fn load_layout_from_path(path: &Path) -> LayoutDirection {
    load_prefs_from_path(path).layout
}

pub fn load_layout() -> LayoutDirection {
    load_layout_from_path(&config_path())
}

pub fn load_last_folder_from_path(path: &Path) -> Option<PathBuf> {
    load_prefs_from_path(path).last_folder
}

pub fn load_last_folder() -> Option<PathBuf> {
    load_last_folder_from_path(&config_path())
}

pub fn load_scripts_folder_from_path(path: &Path) -> Option<PathBuf> {
    load_prefs_from_path(path).scripts_folder
}

pub fn load_scripts_folder() -> Option<PathBuf> {
    load_scripts_folder_from_path(&config_path())
}

/// Default My scripts folder: `%USERPROFILE%\pipes` on Windows, `$HOME/pipes`
/// on macOS and Linux. Not written to `gui.json` until the user picks a folder.
pub fn default_scripts_folder() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            return PathBuf::from(profile).join("pipes");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("pipes");
    }
    PathBuf::from("pipes")
}

/// `--scripts-folder` for this session, else the saved setting, else the default.
pub fn resolve_scripts_folder(cli: Option<&Path>, prefs: &GuiPrefs) -> PathBuf {
    if let Some(p) = cli {
        return p.to_path_buf();
    }
    if let Some(p) = &prefs.scripts_folder {
        return p.clone();
    }
    default_scripts_folder()
}

pub fn save_scripts_folder_to_path(path: &Path, dir: &Path) -> Result<(), String> {
    let mut v = read_config_object(path);
    v[SCRIPTS_FOLDER_KEY] = serde_json::Value::String(dir.to_string_lossy().into_owned());
    write_config_object(path, &v)
}

pub fn save_scripts_folder(dir: &Path) -> Result<(), String> {
    save_scripts_folder_to_path(&config_path(), dir)
}

pub fn load_prefs_from_path(path: &Path) -> GuiPrefs {
    let Ok(text) = std::fs::read_to_string(path) else {
        return GuiPrefs::default();
    };
    parse_prefs(&text).unwrap_or_default()
}

fn parse_prefs(text: &str) -> Option<GuiPrefs> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if !v.is_object() {
        return None;
    }
    Some(prefs_from_value(&v))
}

fn prefs_from_value(v: &serde_json::Value) -> GuiPrefs {
    let show_records = v
        .get(ShowRecords::STORAGE_KEY)
        .and_then(|x| x.as_str())
        .and_then(ShowRecords::parse)
        .unwrap_or_default();
    let layout = v
        .get(LAYOUT_KEY)
        .and_then(|x| x.as_str())
        .and_then(LayoutDirection::parse)
        .unwrap_or_default();
    let last_folder = v
        .get(LAST_FOLDER_KEY)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let scripts_folder = v
        .get(SCRIPTS_FOLDER_KEY)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let pane_layout = v.get(PANE_LAYOUT_KEY).cloned().filter(|x| x.is_object());
    GuiPrefs {
        show_records,
        layout,
        last_folder,
        scripts_folder,
        pane_layout,
    }
}

fn write_prefs_fields(v: &mut serde_json::Value, prefs: &GuiPrefs) {
    v[ShowRecords::STORAGE_KEY] = serde_json::Value::String(prefs.show_records.as_str().into());
    v[LAYOUT_KEY] = serde_json::Value::String(prefs.layout.as_str().into());
    if let Some(dir) = &prefs.last_folder {
        v[LAST_FOLDER_KEY] = serde_json::Value::String(dir.to_string_lossy().into_owned());
    }
    if let Some(dir) = &prefs.scripts_folder {
        v[SCRIPTS_FOLDER_KEY] = serde_json::Value::String(dir.to_string_lossy().into_owned());
    }
    if let Some(layout) = &prefs.pane_layout {
        write_pane_layout_value(v, layout);
    }
}

fn read_config_object(path: &Path) -> serde_json::Value {
    let mut v = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !v.is_object() {
        v = serde_json::json!({});
    }
    v
}

fn write_config_object(path: &Path, v: &serde_json::Value) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let body = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    std::fs::write(path, format!("{body}\n")).map_err(|e| e.to_string())
}

pub fn save_to_path(path: &Path, mode: ShowRecords) -> Result<(), String> {
    let mut v = read_config_object(path);
    v[ShowRecords::STORAGE_KEY] = serde_json::Value::String(mode.as_str().into());
    write_config_object(path, &v)
}

pub fn save_persisted(mode: ShowRecords) -> Result<(), String> {
    save_to_path(&config_path(), mode)
}

pub fn save_layout_to_path(path: &Path, dir: LayoutDirection) -> Result<(), String> {
    let mut v = read_config_object(path);
    v[LAYOUT_KEY] = serde_json::Value::String(dir.as_str().into());
    write_config_object(path, &v)
}

pub fn save_layout(dir: LayoutDirection) -> Result<(), String> {
    save_layout_to_path(&config_path(), dir)
}

pub fn save_last_folder_to_path(path: &Path, dir: &Path) -> Result<(), String> {
    let mut v = read_config_object(path);
    v[LAST_FOLDER_KEY] = serde_json::Value::String(dir.to_string_lossy().into_owned());
    write_config_object(path, &v)
}

pub fn save_last_folder(dir: &Path) -> Result<(), String> {
    save_last_folder_to_path(&config_path(), dir)
}

pub fn save_prefs_to_path(path: &Path, prefs: &GuiPrefs) -> Result<(), String> {
    let mut v = read_config_object(path);
    write_prefs_fields(&mut v, prefs);
    write_config_object(path, &v)
}

fn write_pane_layout_value(v: &mut serde_json::Value, layout: &serde_json::Value) {
    if let (Some(existing), Some(incoming)) = (
        v.get(PANE_LAYOUT_KEY).and_then(|x| x.as_object()).cloned(),
        layout.as_object(),
    ) {
        let mut merged = existing;
        for (k, val) in incoming {
            merged.insert(k.clone(), val.clone());
        }
        v[PANE_LAYOUT_KEY] = serde_json::Value::Object(merged);
    } else {
        v[PANE_LAYOUT_KEY] = layout.clone();
    }
}

/// Write `pane_layout` without dropping other `gui.json` keys, including
/// unknown keys already inside `pane_layout`.
pub fn write_pane_layout(path: &Path, layout: &serde_json::Value) -> Result<(), String> {
    let mut v = read_config_object(path);
    write_pane_layout_value(&mut v, layout);
    write_config_object(path, &v)
}

pub fn save_pane_layout(layout: &serde_json::Value) -> Result<(), String> {
    write_pane_layout(&config_path(), layout)
}

pub fn load_column_widths_from_path(path: &Path) -> HashMap<String, Vec<f32>> {
    let v = read_config_object(path);
    parse_column_widths(&v)
}

pub fn load_column_widths() -> HashMap<String, Vec<f32>> {
    load_column_widths_from_path(&config_path())
}

fn parse_column_widths(v: &serde_json::Value) -> HashMap<String, Vec<f32>> {
    let mut out = HashMap::new();
    let Some(map) = v
        .get(ShowRecords::COLUMN_WIDTHS_KEY)
        .and_then(|x| x.as_object())
    else {
        return out;
    };
    for (k, val) in map {
        let Some(arr) = val.as_array() else {
            continue;
        };
        let widths: Vec<f32> = arr
            .iter()
            .filter_map(|n| n.as_f64().map(|x| x as f32))
            .collect();
        if !widths.is_empty() {
            out.insert(k.clone(), widths);
        }
    }
    out
}

pub fn save_column_widths_to_path(
    path: &Path,
    widths: &HashMap<String, Vec<f32>>,
) -> Result<(), String> {
    let mut v = read_config_object(path);
    let mut obj = serde_json::Map::new();
    for (k, ws) in widths {
        obj.insert(
            k.clone(),
            serde_json::Value::Array(
                ws.iter()
                    .map(|w| serde_json::json!((*w as f64 * 10.0).round() / 10.0))
                    .collect(),
            ),
        );
    }
    v[ShowRecords::COLUMN_WIDTHS_KEY] = serde_json::Value::Object(obj);
    write_config_object(path, &v)
}

pub fn save_column_widths(widths: &HashMap<String, Vec<f32>>) -> Result<(), String> {
    save_column_widths_to_path(&config_path(), widths)
}

pub fn load_grid_frames_from_path(path: &Path) -> HashMap<String, (f32, f32)> {
    let v = read_config_object(path);
    parse_grid_frames(&v)
}

pub fn load_grid_frames() -> HashMap<String, (f32, f32)> {
    load_grid_frames_from_path(&config_path())
}

fn parse_grid_frames(v: &serde_json::Value) -> HashMap<String, (f32, f32)> {
    let mut out = HashMap::new();
    let Some(map) = v
        .get(ShowRecords::GRID_FRAMES_KEY)
        .and_then(|x| x.as_object())
    else {
        return out;
    };
    for (k, val) in map {
        let Some(arr) = val.as_array() else {
            continue;
        };
        if arr.len() < 2 {
            continue;
        }
        let Some(w) = arr[0].as_f64() else {
            continue;
        };
        let Some(h) = arr[1].as_f64() else {
            continue;
        };
        out.insert(k.clone(), (w as f32, h as f32));
    }
    out
}

pub fn save_grid_frames_to_path(
    path: &Path,
    frames: &HashMap<String, (f32, f32)>,
) -> Result<(), String> {
    let mut v = read_config_object(path);
    let mut obj = serde_json::Map::new();
    for (k, (w, h)) in frames {
        obj.insert(
            k.clone(),
            serde_json::json!([
                (*w as f64 * 10.0).round() / 10.0,
                (*h as f64 * 10.0).round() / 10.0
            ]),
        );
    }
    v[ShowRecords::GRID_FRAMES_KEY] = serde_json::Value::Object(obj);
    write_config_object(path, &v)
}

pub fn save_grid_frames(frames: &HashMap<String, (f32, f32)>) -> Result<(), String> {
    save_grid_frames_to_path(&config_path(), frames)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "pipe-gui-show-records-{}-{}-{}.json",
            tag,
            std::process::id(),
            n
        ))
    }

    #[test]
    fn default_is_records_pane() {
        assert_eq!(ShowRecords::default(), ShowRecords::Pane);
        assert!(!ShowRecords::Pane.grids_on_graph());
        assert!(ShowRecords::Graph.grids_on_graph());
        assert!(ShowRecords::Pane.pane_shows_grids());
        assert!(!ShowRecords::Graph.pane_shows_grids());
        assert_eq!(ShowRecords::Pane.chrome(true), RecordsChrome::Grids);
        assert_eq!(ShowRecords::Pane.chrome(false), RecordsChrome::Collapsed);
        assert_eq!(ShowRecords::Graph.chrome(true), RecordsChrome::OnGraphHint);
        assert_eq!(ShowRecords::Graph.chrome(false), RecordsChrome::OnGraphHint);
        assert_eq!(ShowRecords::Pane.label(), "In Records pane");
        assert_eq!(ShowRecords::Graph.label(), "On the graph");
        assert_eq!(
            ShowRecords::ON_GRAPH_PANE_HINT,
            "Records show on the graph. Switch Show records to In Records pane to see them here."
        );
        let hint = ShowRecords::ON_GRAPH_PANE_HINT;
        assert!(!hint.to_lowercase().contains("debugger"));
        assert!(!hint.to_lowercase().contains("lane"));
    }

    #[test]
    fn parse_accepts_short_and_label_forms() {
        assert_eq!(ShowRecords::parse("pane"), Some(ShowRecords::Pane));
        assert_eq!(ShowRecords::parse("graph"), Some(ShowRecords::Graph));
        assert_eq!(
            ShowRecords::parse("In Records pane"),
            Some(ShowRecords::Pane)
        );
        assert_eq!(ShowRecords::parse("On the graph"), Some(ShowRecords::Graph));
        assert!(ShowRecords::parse("lanes").is_none());
        assert!(ShowRecords::parse("debugger").is_none());
    }

    #[test]
    fn config_roundtrip_survives_a_new_session() {
        let path = temp_path("roundtrip");
        let _ = fs::remove_file(&path);
        assert_eq!(load_from_path(&path), ShowRecords::Pane);
        save_to_path(&path, ShowRecords::Graph).unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Graph);
        // Restart / Run again do not rewrite this file. Loading again
        // still returns the user's choice.
        assert_eq!(load_from_path(&path), ShowRecords::Graph);
        save_to_path(&path, ShowRecords::Pane).unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Pane);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"show_records\": \"pane\""), "{text}");
        assert!(!text.to_lowercase().contains("debugger"));
        assert!(!text.to_lowercase().contains("lane"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_preserves_other_keys() {
        let path = temp_path("preserve");
        fs::write(&path, "{\n  \"theme\": \"dark\"\n}\n").unwrap();
        save_to_path(&path, ShowRecords::Graph).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert!(text.contains("\"show_records\": \"graph\""), "{text}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn malformed_config_falls_back_to_pane() {
        let path = temp_path("bad");
        fs::write(&path, "not json").unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Pane);
        fs::write(&path, "{\"show_records\": 3}").unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Pane);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn column_widths_roundtrip_without_dropping_show_records() {
        let path = temp_path("cols");
        save_to_path(&path, ShowRecords::Graph).unwrap();
        let mut map = HashMap::new();
        map.insert("stage:2:recv".into(), vec![52.0, 220.0]);
        save_column_widths_to_path(&path, &map).unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Graph);
        let loaded = load_column_widths_from_path(&path);
        assert_eq!(
            loaded.get("stage:2:recv").cloned().unwrap(),
            vec![52.0, 220.0]
        );
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"show_records\": \"graph\""), "{text}");
        assert!(!text.to_lowercase().contains("debugger"));
        assert!(!text.to_lowercase().contains("lane"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn grid_frames_roundtrip_without_dropping_show_records() {
        let path = temp_path("frames");
        save_to_path(&path, ShowRecords::Graph).unwrap();
        let mut map = HashMap::new();
        map.insert("stage:2:recv".into(), (320.0, 180.0));
        save_grid_frames_to_path(&path, &map).unwrap();
        assert_eq!(load_from_path(&path), ShowRecords::Graph);
        let loaded = load_grid_frames_from_path(&path);
        assert_eq!(loaded.get("stage:2:recv").copied().unwrap(), (320.0, 180.0));
        let mut cols = HashMap::new();
        cols.insert("stage:2:recv".into(), vec![80.0, 240.0]);
        save_column_widths_to_path(&path, &cols).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"show_records\": \"graph\""), "{text}");
        assert!(text.contains("\"grid_frames\""), "{text}");
        assert!(text.contains("column_widths"), "{text}");
        assert!(!text.to_lowercase().contains("debugger"));
        assert!(!text.to_lowercase().contains("lane"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn prefs_defaults_when_file_is_missing() {
        let path = temp_path("missing");
        let _ = fs::remove_file(&path);
        assert_eq!(load_prefs_from_path(&path), GuiPrefs::default());
        assert_eq!(load_layout_from_path(&path), LayoutDirection::Horizontal);
        assert_eq!(load_last_folder_from_path(&path), None);
        assert_eq!(load_scripts_folder_from_path(&path), None);
        assert_eq!(load_from_path(&path), ShowRecords::Pane);
        assert_eq!(load_prefs_from_path(&path).pane_layout, None);
    }

    #[test]
    fn prefs_defaults_when_file_is_corrupt() {
        let path = temp_path("corrupt");
        fs::write(&path, "not json {").unwrap();
        assert_eq!(load_prefs_from_path(&path), GuiPrefs::default());
        fs::write(&path, "[1, 2]").unwrap();
        assert_eq!(load_prefs_from_path(&path), GuiPrefs::default());
        fs::write(
            &path,
            r#"{ "show_records": 3, "layout": true, "last_folder": 9 }"#,
        )
        .unwrap();
        let prefs = load_prefs_from_path(&path);
        assert_eq!(prefs.show_records, ShowRecords::Pane);
        assert_eq!(prefs.layout, LayoutDirection::Horizontal);
        assert_eq!(prefs.last_folder, None);
        assert_eq!(prefs.scripts_folder, None);
        assert_eq!(prefs.pane_layout, None);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn prefs_roundtrip_layout_folder_and_show_records() {
        let path = temp_path("prefs");
        let _ = fs::remove_file(&path);
        let folder = std::env::temp_dir().join("pipe-gui-last-folder");
        let scripts = std::env::temp_dir().join("pipe-gui-scripts-folder");
        let prefs = GuiPrefs {
            show_records: ShowRecords::Graph,
            layout: LayoutDirection::Vertical,
            last_folder: Some(folder.clone()),
            scripts_folder: Some(scripts.clone()),
            pane_layout: None,
        };
        save_prefs_to_path(&path, &prefs).unwrap();
        assert_eq!(load_prefs_from_path(&path), prefs);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"show_records\": \"graph\""), "{text}");
        assert!(text.contains("\"layout\": \"vertical\""), "{text}");
        assert!(text.contains("last_folder"), "{text}");
        assert!(text.contains("scripts_folder"), "{text}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn partial_file_fills_missing_keys_with_defaults() {
        let path = temp_path("partial");
        fs::write(&path, "{\n  \"show_records\": \"graph\"\n}\n").unwrap();
        let prefs = load_prefs_from_path(&path);
        assert_eq!(prefs.show_records, ShowRecords::Graph);
        assert_eq!(prefs.layout, LayoutDirection::Horizontal);
        assert_eq!(prefs.last_folder, None);
        assert_eq!(prefs.scripts_folder, None);
        save_layout_to_path(&path, LayoutDirection::Vertical).unwrap();
        let prefs = load_prefs_from_path(&path);
        assert_eq!(prefs.show_records, ShowRecords::Graph);
        assert_eq!(prefs.layout, LayoutDirection::Vertical);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn save_each_field_keeps_unknown_keys() {
        let path = temp_path("extend");
        fs::write(
            &path,
            "{\n  \"theme\": \"dark\",\n  \"panel_layout\": { \"source\": 0.3 }\n}\n",
        )
        .unwrap();
        save_layout_to_path(&path, LayoutDirection::Vertical).unwrap();
        save_last_folder_to_path(&path, Path::new("/tmp/pipes")).unwrap();
        save_to_path(&path, ShowRecords::Graph).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert!(text.contains("\"panel_layout\""), "{text}");
        assert!(text.contains("\"layout\": \"vertical\""), "{text}");
        assert!(text.contains("\"show_records\": \"graph\""), "{text}");
        assert!(text.contains("last_folder"), "{text}");
        let loaded = load_prefs_from_path(&path);
        assert_eq!(loaded.layout, LayoutDirection::Vertical);
        assert_eq!(loaded.show_records, ShowRecords::Graph);
        assert_eq!(loaded.last_folder.as_deref(), Some(Path::new("/tmp/pipes")));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn empty_last_folder_is_treated_as_unset() {
        let path = temp_path("empty-folder");
        fs::write(&path, "{\n  \"last_folder\": \"  \"\n}\n").unwrap();
        assert_eq!(load_last_folder_from_path(&path), None);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn folder_of_pipe_uses_parent_or_cwd() {
        let nested = PathBuf::from("examples").join("demo.pipe");
        assert_eq!(folder_of_pipe(&nested), Some(PathBuf::from("examples")));
        let bare = folder_of_pipe(Path::new("demo.pipe")).unwrap();
        assert_eq!(bare, std::env::current_dir().unwrap());
    }

    #[test]
    fn save_prefs_without_folder_does_not_clear_one() {
        let path = temp_path("keep-folder");
        save_last_folder_to_path(&path, Path::new("/kept")).unwrap();
        save_prefs_to_path(
            &path,
            &GuiPrefs {
                show_records: ShowRecords::Graph,
                layout: LayoutDirection::Vertical,
                last_folder: None,
                scripts_folder: None,
                pane_layout: None,
            },
        )
        .unwrap();
        assert_eq!(
            load_last_folder_from_path(&path),
            Some(PathBuf::from("/kept"))
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn scripts_folder_roundtrips_and_keeps_unknown_keys() {
        let path = temp_path("scripts-folder");
        fs::write(&path, "{\n  \"theme\": \"dark\"\n}\n").unwrap();
        let folder = std::env::temp_dir().join("pipe-gui-my-scripts");
        save_scripts_folder_to_path(&path, &folder).unwrap();
        let loaded = load_prefs_from_path(&path);
        assert_eq!(loaded.scripts_folder.as_deref(), Some(folder.as_path()));
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert!(text.contains("scripts_folder"), "{text}");
        save_prefs_to_path(
            &path,
            &GuiPrefs {
                show_records: ShowRecords::Graph,
                layout: LayoutDirection::Horizontal,
                last_folder: None,
                scripts_folder: None,
                pane_layout: None,
            },
        )
        .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert_eq!(
            load_scripts_folder_from_path(&path),
            Some(folder),
            "unset scripts_folder must not clear a stored one"
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn default_scripts_folder_is_home_pipes() {
        let _g = env_lock();
        let home = unique_home("home");
        let restore = set_home(&home);
        assert_eq!(default_scripts_folder(), home.join("pipes"));
        restore();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn scripts_folder_cli_beats_saved_beats_default() {
        let _g = env_lock();
        let home = unique_home("home-prec");
        let restore = set_home(&home);
        let saved = PathBuf::from("/saved/scripts");
        let cli = PathBuf::from("/cli/scripts");
        let prefs = GuiPrefs {
            scripts_folder: Some(saved.clone()),
            ..GuiPrefs::default()
        };
        assert_eq!(
            resolve_scripts_folder(Some(&cli), &prefs),
            cli,
            "--scripts-folder wins"
        );
        assert_eq!(
            resolve_scripts_folder(None, &prefs),
            saved,
            "saved setting beats the default"
        );
        assert_eq!(
            resolve_scripts_folder(None, &GuiPrefs::default()),
            home.join("pipes"),
            "no setting uses <home>/pipes"
        );
        restore();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn pane_layout_roundtrip_keeps_unknown_keys() {
        let path = temp_path("pane-layout");
        fs::write(
            &path,
            "{\n  \"theme\": \"dark\",\n  \"pane_layout\": { \"custom\": 1 }\n}\n",
        )
        .unwrap();
        let layout = serde_json::json!({
            "version": 1,
            "dock": { "note": "placeholder" },
            "pinned": { "source": true }
        });
        write_pane_layout(&path, &layout).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert!(text.contains("\"custom\": 1"), "{text}");
        assert!(text.contains("\"version\": 1"), "{text}");
        assert!(!text.to_lowercase().contains("debugger"));
        let prefs = load_prefs_from_path(&path);
        assert!(prefs.pane_layout.is_some());
        save_prefs_to_path(
            &path,
            &GuiPrefs {
                show_records: ShowRecords::Pane,
                layout: LayoutDirection::Horizontal,
                last_folder: None,
                scripts_folder: None,
                pane_layout: None,
            },
        )
        .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("pane_layout"),
            "unset pane_layout must not clear a stored one: {text}"
        );
        let _ = fs::remove_file(&path);
    }

    fn env_lock() -> std::sync::MutexGuard<'static, ()> {
        static M: std::sync::Mutex<()> = std::sync::Mutex::new(());
        M.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn unique_home(tag: &str) -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let p = std::env::temp_dir().join(format!(
            "pipe-gui-home-{}-{}-{}",
            tag,
            std::process::id(),
            n
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn set_home(home: &Path) -> impl FnOnce() {
        #[cfg(windows)]
        let key = "USERPROFILE";
        #[cfg(not(windows))]
        let key = "HOME";
        let old = std::env::var_os(key);
        std::env::set_var(key, home);
        move || match old {
            Some(v) => std::env::set_var(key, v),
            None => std::env::remove_var(key),
        }
    }
}
