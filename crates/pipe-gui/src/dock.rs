//! Dockable panes for the GUI.
//!
//! Toolbar and the Marks legend stay fixed. Source, Palette, Graph,
//! Properties, Records, and Console sit in an `egui_dock` tree. Graph
//! cannot be closed. Auto-hide is ours: unpin a pane and it collapses
//! to a labelled strip on an edge.

use std::collections::{HashMap, HashSet};

use egui::{Color32, Margin, Rect, Style as EguiStyle, Vec2};
use egui_dock::{DockState, NodeIndex, Style as DockStyle};
use serde::{Deserialize, Serialize};

use crate::theme;

pub const PANE_LAYOUT_VERSION: u32 = 1;

/// Width of an auto-hide strip along an edge.
pub const AUTO_HIDE_STRIP: f32 = 22.0;
/// Width of a left/right slide-out.
pub const AUTO_HIDE_SIDE: f32 = 360.0;
/// Height of a top/bottom slide-out.
pub const AUTO_HIDE_BAND: f32 = 240.0;

/// Dockable pane. Graph is the central canvas and cannot be closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneKind {
    Source,
    Palette,
    Graph,
    Properties,
    Records,
    Console,
}

impl PaneKind {
    pub const ALL: [Self; 6] = [
        Self::Source,
        Self::Palette,
        Self::Graph,
        Self::Properties,
        Self::Records,
        Self::Console,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Source => "Source",
            Self::Palette => "Palette",
            Self::Graph => "Graph",
            Self::Properties => "Properties",
            Self::Records => "Records",
            Self::Console => "Console and messages",
        }
    }

    pub fn short_title(self) -> &'static str {
        match self {
            Self::Console => "Console",
            other => other.title(),
        }
    }

    pub fn can_close(self) -> bool {
        !matches!(self, Self::Graph)
    }

    pub fn can_auto_hide(self) -> bool {
        self.can_close()
    }

    pub fn default_edge(self) -> DockEdge {
        match self {
            Self::Source | Self::Palette => DockEdge::Left,
            Self::Properties => DockEdge::Right,
            Self::Records | Self::Console => DockEdge::Bottom,
            Self::Graph => DockEdge::Left,
        }
    }
}

/// Edge used for auto-hide strips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockEdge {
    Left,
    Right,
    Top,
    Bottom,
}

impl DockEdge {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];
}

/// Screenshot aid: a layout that is obviously not the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DockPreset {
    #[default]
    SavedOrDefault,
    Rearranged,
}

impl DockPreset {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "default" | "saved" => Some(Self::SavedOrDefault),
            "rearranged" => Some(Self::Rearranged),
            _ => None,
        }
    }
}

/// Queued after `DockArea` returns so we do not mutate the tree while it draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutAction {
    Close(PaneKind),
    Reopen(PaneKind),
    Unpin(PaneKind),
    Pin(PaneKind),
    Reset,
    Reveal(PaneKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoHideState {
    pub edge: DockEdge,
    pub revealed: bool,
}

/// Live dock tree plus pin / auto-hide extras.
pub struct WorkspaceLayout {
    pub dock: DockState<PaneKind>,
    pub pinned: HashMap<PaneKind, bool>,
    pub auto_hidden: HashMap<PaneKind, AutoHideState>,
    pub last_rects: HashMap<PaneKind, Rect>,
    pub pending: Vec<LayoutAction>,
    pub dock_area: Rect,
    last_saved: Option<String>,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        Self {
            dock: default_dock(),
            pinned: default_pins(),
            auto_hidden: HashMap::new(),
            last_rects: HashMap::new(),
            pending: Vec::new(),
            dock_area: Rect::NOTHING,
            last_saved: None,
        }
    }
}

impl Clone for WorkspaceLayout {
    fn clone(&self) -> Self {
        Self {
            dock: self.dock.clone(),
            pinned: self.pinned.clone(),
            auto_hidden: self.auto_hidden.clone(),
            last_rects: self.last_rects.clone(),
            pending: self.pending.clone(),
            dock_area: self.dock_area,
            last_saved: self.last_saved.clone(),
        }
    }
}

fn default_pins() -> HashMap<PaneKind, bool> {
    PaneKind::ALL.into_iter().map(|p| (p, true)).collect()
}

/// Default tree: Source | Palette | Graph | Properties on top, Records then
/// Console below. Fractions match the previous fixed panes on a 1440-wide
/// window (Source 380, Palette 220, Properties 300, Records 240, Console 100).
pub fn default_dock() -> DockState<PaneKind> {
    let mut dock = DockState::new(vec![PaneKind::Graph]);
    let [top, _console] =
        dock.main_surface_mut()
            .split_below(NodeIndex::root(), 0.867, vec![PaneKind::Console]);
    let [graph, _records] =
        dock.main_surface_mut()
            .split_below(top, 0.633, vec![PaneKind::Records]);
    let [graph, _props] =
        dock.main_surface_mut()
            .split_right(graph, 0.792, vec![PaneKind::Properties]);
    let [graph, palette] =
        dock.main_surface_mut()
            .split_left(graph, 0.474, vec![PaneKind::Palette]);
    let _ = dock
        .main_surface_mut()
        .split_left(palette, 0.367, vec![PaneKind::Source]);
    let _ = graph;
    dock
}

/// Docs / screenshot layout: Palette left, Graph center, Source right,
/// Properties | Records | Console along the bottom.
pub fn rearranged_dock() -> DockState<PaneKind> {
    let mut dock = DockState::new(vec![PaneKind::Graph]);
    let [top, bottom] =
        dock.main_surface_mut()
            .split_below(NodeIndex::root(), 0.62, vec![PaneKind::Records]);
    let [graph, _source] = dock
        .main_surface_mut()
        .split_right(top, 0.72, vec![PaneKind::Source]);
    let _ = dock
        .main_surface_mut()
        .split_left(graph, 0.78, vec![PaneKind::Palette]);
    let [records, _console] =
        dock.main_surface_mut()
            .split_right(bottom, 0.55, vec![PaneKind::Console]);
    let _ = dock
        .main_surface_mut()
        .split_left(records, 0.62, vec![PaneKind::Properties]);
    dock
}

impl WorkspaceLayout {
    pub fn default_layout() -> Self {
        Self::default()
    }

    pub fn rearranged() -> Self {
        Self {
            dock: rearranged_dock(),
            ..Self::default()
        }
    }

    pub fn from_prefs_value(v: Option<&serde_json::Value>) -> Self {
        match v {
            Some(v) => Self::from_json(v).unwrap_or_default(),
            None => Self::default(),
        }
    }

    /// Parse a `pane_layout` object. `None` means fall back to the default.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let version = v.get("version").and_then(|x| x.as_u64())?;
        if version != u64::from(PANE_LAYOUT_VERSION) {
            return None;
        }
        let dock_v = v.get("dock")?;
        let dock: DockState<PaneKind> = serde_json::from_value(dock_v.clone()).ok()?;
        if !dock_is_usable(&dock) {
            return None;
        }
        let mut pinned = default_pins();
        if let Some(map) = v.get("pinned").and_then(|x| x.as_object()) {
            for (k, val) in map {
                if let (Some(pane), Some(flag)) = (parse_pane_key(k), val.as_bool()) {
                    pinned.insert(pane, flag);
                }
            }
        }
        pinned.insert(PaneKind::Graph, true);
        let mut auto_hidden = HashMap::new();
        if let Some(map) = v.get("auto_hidden").and_then(|x| x.as_object()) {
            for (k, val) in map {
                let Some(pane) = parse_pane_key(k) else {
                    continue;
                };
                if !pane.can_auto_hide() {
                    continue;
                }
                let edge = match val {
                    serde_json::Value::String(s) => parse_edge(s),
                    serde_json::Value::Object(o) => {
                        o.get("edge").and_then(|x| x.as_str()).and_then(parse_edge)
                    }
                    _ => None,
                };
                if let Some(edge) = edge {
                    auto_hidden.insert(
                        pane,
                        AutoHideState {
                            edge,
                            revealed: false,
                        },
                    );
                }
            }
        }
        // A pane cannot live in the tree and on a strip.
        auto_hidden.retain(|pane, _| dock.find_tab(pane).is_none());
        Some(Self {
            dock,
            pinned,
            auto_hidden,
            last_rects: HashMap::new(),
            pending: Vec::new(),
            dock_area: Rect::NOTHING,
            last_saved: None,
        })
    }

    pub fn to_json(&self) -> serde_json::Value {
        let mut dock_v = serde_json::to_value(&self.dock).unwrap_or_else(|_| serde_json::json!({}));
        sanitize_dock_json(&mut dock_v);
        let mut pinned = serde_json::Map::new();
        for pane in PaneKind::ALL {
            pinned.insert(
                pane_key(pane).into(),
                serde_json::Value::Bool(self.is_pinned(pane)),
            );
        }
        let mut hidden = serde_json::Map::new();
        for pane in PaneKind::ALL {
            if let Some(state) = self.auto_hidden.get(&pane) {
                hidden.insert(
                    pane_key(pane).into(),
                    serde_json::Value::String(edge_key(state.edge).into()),
                );
            }
        }
        serde_json::json!({
            "version": PANE_LAYOUT_VERSION,
            "dock": dock_v,
            "pinned": pinned,
            "auto_hidden": hidden,
        })
    }

    pub fn signature(&self) -> String {
        let mut v = self.to_json();
        round_json_numbers(&mut v, 4);
        serde_json::to_string(&v).unwrap_or_default()
    }

    pub fn is_pinned(&self, pane: PaneKind) -> bool {
        if pane == PaneKind::Graph {
            return true;
        }
        self.pinned.get(&pane).copied().unwrap_or(true)
    }

    pub fn is_in_dock(&self, pane: PaneKind) -> bool {
        self.dock.find_tab(&pane).is_some()
    }

    pub fn is_auto_hidden(&self, pane: PaneKind) -> bool {
        self.auto_hidden.contains_key(&pane)
    }

    /// In the tree or on an auto-hide strip (not fully closed).
    pub fn is_listed(&self, pane: PaneKind) -> bool {
        pane == PaneKind::Graph || self.is_in_dock(pane) || self.is_auto_hidden(pane)
    }

    pub fn pane_set(&self) -> HashSet<PaneKind> {
        let mut set: HashSet<PaneKind> = self.dock.iter_all_tabs().map(|(_, t)| *t).collect();
        set.extend(self.auto_hidden.keys().copied());
        set
    }

    pub fn hidden_on(&self, edge: DockEdge) -> Vec<PaneKind> {
        let mut out: Vec<PaneKind> = self
            .auto_hidden
            .iter()
            .filter(|(_, s)| s.edge == edge)
            .map(|(p, _)| *p)
            .collect();
        out.sort_by_key(|p| p.title());
        out
    }

    pub fn revealed(&self) -> Option<PaneKind> {
        self.auto_hidden
            .iter()
            .find(|(_, s)| s.revealed)
            .map(|(p, _)| *p)
    }

    pub fn queue(&mut self, action: LayoutAction) {
        self.pending.push(action);
    }

    pub fn apply_pending(&mut self) {
        let actions = std::mem::take(&mut self.pending);
        for action in actions {
            match action {
                LayoutAction::Close(pane) => self.close_pane(pane),
                LayoutAction::Reopen(pane) => self.reopen(pane),
                LayoutAction::Unpin(pane) => self.unpin(pane),
                LayoutAction::Pin(pane) => self.pin(pane),
                LayoutAction::Reset => *self = Self::default(),
                LayoutAction::Reveal(pane) => self.reveal(pane),
            }
        }
        self.ensure_graph();
    }

    pub fn close_pane(&mut self, pane: PaneKind) {
        if !pane.can_close() {
            return;
        }
        self.auto_hidden.remove(&pane);
        if let Some(loc) = self.dock.find_tab(&pane) {
            self.dock.remove_tab(loc);
        }
    }

    pub fn reopen(&mut self, pane: PaneKind) {
        if pane == PaneKind::Graph {
            self.ensure_graph();
            self.focus_pane(pane);
            return;
        }
        if self.auto_hidden.remove(&pane).is_some() {
            self.pinned.insert(pane, true);
            dock_at_edge(&mut self.dock, pane, pane.default_edge());
            self.focus_pane(pane);
            return;
        }
        if self.is_in_dock(pane) {
            self.focus_pane(pane);
            return;
        }
        self.pinned.insert(pane, true);
        dock_at_edge(&mut self.dock, pane, pane.default_edge());
        self.focus_pane(pane);
    }

    pub fn unpin(&mut self, pane: PaneKind) {
        if !pane.can_auto_hide() {
            return;
        }
        let edge = self.edge_for(pane);
        if let Some(loc) = self.dock.find_tab(&pane) {
            self.dock.remove_tab(loc);
        }
        self.pinned.insert(pane, false);
        self.auto_hidden.insert(
            pane,
            AutoHideState {
                edge,
                revealed: false,
            },
        );
    }

    pub fn pin(&mut self, pane: PaneKind) {
        let edge = self
            .auto_hidden
            .remove(&pane)
            .map(|s| s.edge)
            .unwrap_or_else(|| pane.default_edge());
        self.pinned.insert(pane, true);
        if !self.is_in_dock(pane) {
            dock_at_edge(&mut self.dock, pane, edge);
        }
        self.focus_pane(pane);
    }

    pub fn reveal(&mut self, pane: PaneKind) {
        for (p, state) in self.auto_hidden.iter_mut() {
            state.revealed = *p == pane;
        }
    }

    pub fn collapse_revealed(&mut self) {
        for state in self.auto_hidden.values_mut() {
            state.revealed = false;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn ensure_graph(&mut self) {
        if self.dock.find_tab(&PaneKind::Graph).is_none() {
            self.dock.push_to_first_leaf(PaneKind::Graph);
        }
    }

    pub fn focus_pane(&mut self, pane: PaneKind) {
        if let Some((surface, node, tab)) = self.dock.find_tab(&pane) {
            self.dock.set_focused_node_and_surface((surface, node));
            self.dock.set_active_tab((surface, node, tab));
        }
    }

    fn edge_for(&self, pane: PaneKind) -> DockEdge {
        if let Some(state) = self.auto_hidden.get(&pane) {
            return state.edge;
        }
        infer_edge(
            self.last_rects.get(&pane).copied(),
            self.dock_area,
            pane.default_edge(),
        )
    }

    /// True when the serialized layout changed and should be written.
    pub fn take_dirty(&mut self) -> bool {
        let sig = self.signature();
        if self.last_saved.as_ref() == Some(&sig) {
            return false;
        }
        self.last_saved = Some(sig);
        true
    }

    pub fn mark_clean(&mut self) {
        self.last_saved = Some(self.signature());
    }
}

fn parse_pane_key(s: &str) -> Option<PaneKind> {
    match s {
        "source" => Some(PaneKind::Source),
        "palette" => Some(PaneKind::Palette),
        "graph" => Some(PaneKind::Graph),
        "properties" => Some(PaneKind::Properties),
        "records" => Some(PaneKind::Records),
        "console" => Some(PaneKind::Console),
        _ => None,
    }
}

fn pane_key(pane: PaneKind) -> &'static str {
    match pane {
        PaneKind::Source => "source",
        PaneKind::Palette => "palette",
        PaneKind::Graph => "graph",
        PaneKind::Properties => "properties",
        PaneKind::Records => "records",
        PaneKind::Console => "console",
    }
}

fn parse_edge(s: &str) -> Option<DockEdge> {
    match s {
        "left" => Some(DockEdge::Left),
        "right" => Some(DockEdge::Right),
        "top" => Some(DockEdge::Top),
        "bottom" => Some(DockEdge::Bottom),
        _ => None,
    }
}

fn edge_key(edge: DockEdge) -> &'static str {
    match edge {
        DockEdge::Left => "left",
        DockEdge::Right => "right",
        DockEdge::Top => "top",
        DockEdge::Bottom => "bottom",
    }
}

fn dock_is_usable(dock: &DockState<PaneKind>) -> bool {
    let mut seen = HashSet::new();
    let mut has_graph = false;
    for (_, tab) in dock.iter_all_tabs() {
        if !seen.insert(*tab) {
            return false;
        }
        if *tab == PaneKind::Graph {
            has_graph = true;
        }
    }
    has_graph
}

fn dock_at_edge(dock: &mut DockState<PaneKind>, pane: PaneKind, edge: DockEdge) {
    if dock.find_tab(&pane).is_some() {
        return;
    }
    let Some((surface, node, _)) = dock.find_tab(&PaneKind::Graph) else {
        dock.push_to_first_leaf(pane);
        return;
    };
    if !surface.is_main() {
        dock.push_to_focused_leaf(pane);
        return;
    }
    let tree = dock.main_surface_mut();
    match edge {
        DockEdge::Left => {
            let _ = tree.split_left(node, 0.78, vec![pane]);
        }
        DockEdge::Right => {
            let _ = tree.split_right(node, 0.78, vec![pane]);
        }
        DockEdge::Top => {
            let _ = tree.split_above(node, 0.78, vec![pane]);
        }
        DockEdge::Bottom => {
            let _ = tree.split_below(node, 0.78, vec![pane]);
        }
    }
}

/// Pick an auto-hide edge from the last known pane rectangle.
pub fn infer_edge(pane: Option<Rect>, dock: Rect, fallback: DockEdge) -> DockEdge {
    let Some(pane) = pane.filter(|r| r.width() > 1.0 && r.height() > 1.0) else {
        return fallback;
    };
    if dock.width() <= 1.0 || dock.height() <= 1.0 {
        return fallback;
    }
    let c = pane.center();
    let left_band = dock.left() + dock.width() * 0.28;
    let right_band = dock.right() - dock.width() * 0.28;
    let top_band = dock.top() + dock.height() * 0.28;
    let bottom_band = dock.bottom() - dock.height() * 0.28;
    if c.x <= left_band {
        DockEdge::Left
    } else if c.x >= right_band {
        DockEdge::Right
    } else if c.y >= bottom_band {
        DockEdge::Bottom
    } else if c.y <= top_band {
        DockEdge::Top
    } else {
        fallback
    }
}

fn zero_rect() -> serde_json::Value {
    serde_json::json!({ "min": [0.0, 0.0], "max": [0.0, 0.0] })
}

/// Drop per-frame rects and non-finite numbers so JSON round-trips.
fn sanitize_dock_json(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            if let Some(rect) = map.get_mut("rect") {
                *rect = zero_rect();
            }
            if let Some(viewport) = map.get_mut("viewport") {
                *viewport = zero_rect();
            }
            if let Some(dragged) = map.get_mut("dragged") {
                *dragged = serde_json::Value::Bool(false);
            }
            if let Some(new) = map.get_mut("new") {
                *new = serde_json::Value::Bool(false);
            }
            if let Some(screen) = map.get_mut("screen_rect") {
                if !rect_value_is_finite(screen) {
                    *screen = serde_json::Value::Null;
                }
            }
            for val in map.values_mut() {
                sanitize_dock_json(val);
            }
        }
        serde_json::Value::Array(arr) => {
            for val in arr {
                sanitize_dock_json(val);
            }
        }
        serde_json::Value::Number(n) => {
            if n.as_f64().is_some_and(|x| !x.is_finite()) {
                *v = serde_json::json!(0.0);
            }
        }
        serde_json::Value::Null => {}
        _ => {}
    }
}

fn rect_value_is_finite(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Null => false,
        serde_json::Value::Object(map) => {
            number_pair_finite(map.get("min")) && number_pair_finite(map.get("max"))
        }
        serde_json::Value::Array(arr) if arr.len() == 4 => arr.iter().all(json_finite),
        _ => json_finite(v),
    }
}

fn number_pair_finite(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Array(arr)) if arr.len() == 2 => arr.iter().all(json_finite),
        Some(serde_json::Value::Object(map)) => {
            json_finite(map.get("x").unwrap_or(&serde_json::Value::Null))
                && json_finite(map.get("y").unwrap_or(&serde_json::Value::Null))
        }
        _ => false,
    }
}

fn json_finite(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Number(n) => n.as_f64().is_some_and(|x| x.is_finite()),
        serde_json::Value::Array(arr) => arr.iter().all(json_finite),
        serde_json::Value::Object(map) => map.values().all(json_finite),
        serde_json::Value::Null => false,
        _ => true,
    }
}

fn round_json_numbers(v: &mut serde_json::Value, digits: i32) {
    match v {
        serde_json::Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if f.is_finite() {
                    let p = 10f64.powi(digits);
                    let r = (f * p).round() / p;
                    if let Some(num) = serde_json::Number::from_f64(r) {
                        *v = serde_json::Value::Number(num);
                    }
                }
            }
        }
        serde_json::Value::Object(map) => {
            for val in map.values_mut() {
                round_json_numbers(val, digits);
            }
        }
        serde_json::Value::Array(arr) => {
            for val in arr {
                round_json_numbers(val, digits);
            }
        }
        _ => {}
    }
}

pub fn dock_style(egui_style: &EguiStyle) -> DockStyle {
    let mut style = DockStyle::from_egui(egui_style);
    style.main_surface_border_stroke = egui::Stroke::new(1.0_f32, theme::BORDER);
    style.tab_bar.bg_fill = theme::PANEL;
    style.tab_bar.height = 24.0;
    style.tab_bar.hline_color = theme::BORDER;
    style.tab_bar.fill_tab_bar = true;
    style.tab_bar.inner_margin = Margin::symmetric(4, 0);
    style.separator.width = 2.0;
    style.separator.extra_interact_width = 6.0;
    style.separator.color_idle = theme::BORDER;
    style.separator.color_hovered = theme::ACCENT_DIM;
    style.separator.color_dragged = theme::ACCENT;
    style.tab.active.bg_fill = theme::PANEL_ALT;
    style.tab.focused.bg_fill = theme::PANEL_ALT;
    style.tab.hovered.bg_fill = Color32::from_rgb(40, 48, 60);
    style.tab.inactive.bg_fill = theme::PANEL;
    style.tab.tab_body.bg_fill = theme::PANEL;
    style.tab.tab_body.inner_margin = Margin::same(8);
    style.overlay.selection_color = Color32::from_rgba_unmultiplied(56, 166, 255, 40);
    style
}

pub fn overlay_size(edge: DockEdge, area: Rect) -> Vec2 {
    match edge {
        DockEdge::Left | DockEdge::Right => Vec2::new(
            AUTO_HIDE_SIDE.min(area.width() * 0.45).max(180.0),
            area.height(),
        ),
        DockEdge::Top | DockEdge::Bottom => Vec2::new(
            area.width(),
            AUTO_HIDE_BAND.min(area.height() * 0.45).max(120.0),
        ),
    }
}

pub fn overlay_rect(edge: DockEdge, area: Rect) -> Rect {
    let size = overlay_size(edge, area);
    match edge {
        DockEdge::Left => Rect::from_min_size(area.min, size),
        DockEdge::Right => Rect::from_min_size(egui::pos2(area.max.x - size.x, area.min.y), size),
        DockEdge::Top => Rect::from_min_size(area.min, size),
        DockEdge::Bottom => Rect::from_min_size(egui::pos2(area.min.x, area.max.y - size.y), size),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> serde_json::Value {
        WorkspaceLayout::default().to_json()
    }

    #[test]
    fn default_tree_has_every_pane_once_and_graph() {
        let ws = WorkspaceLayout::default();
        let tabs: Vec<PaneKind> = ws.dock.iter_all_tabs().map(|(_, t)| *t).collect();
        assert_eq!(tabs.len(), 6, "{tabs:?}");
        for pane in PaneKind::ALL {
            assert!(ws.is_in_dock(pane), "missing {pane:?}");
            assert!(ws.is_pinned(pane));
        }
        assert!(ws.auto_hidden.is_empty());
        assert!(dock_is_usable(&ws.dock));
    }

    #[test]
    fn auto_hidden_and_unpinned_roundtrip() {
        let mut ws = WorkspaceLayout::default();
        ws.unpin(PaneKind::Source);
        ws.close_pane(PaneKind::Console);
        let json = ws.to_json();
        let loaded = WorkspaceLayout::from_json(&json).expect("auto-hide roundtrip");
        assert!(loaded.is_auto_hidden(PaneKind::Source));
        assert!(!loaded.is_in_dock(PaneKind::Source));
        assert!(!loaded.is_pinned(PaneKind::Source));
        assert!(!loaded.is_listed(PaneKind::Console));
        assert!(loaded.is_in_dock(PaneKind::Graph));
        assert!(loaded.is_in_dock(PaneKind::Palette));
    }

    #[test]
    fn layout_json_roundtrip() {
        let ws = WorkspaceLayout::default();
        let json = ws.to_json();
        let text = serde_json::to_string_pretty(&json).unwrap();
        assert!(text.contains("\"version\": 1"), "{text}");
        assert!(text.contains("\"graph\""), "{text}");
        assert!(!text.to_lowercase().contains("debugger"));
        assert!(!text.to_lowercase().contains("lane"));
        let loaded = WorkspaceLayout::from_json(&json).expect("roundtrip");
        assert_eq!(loaded.pane_set(), ws.pane_set());
        for pane in PaneKind::ALL {
            assert!(loaded.is_in_dock(pane), "missing {pane:?}");
            assert!(loaded.is_pinned(pane));
        }
        let again = WorkspaceLayout::from_json(&loaded.to_json()).unwrap();
        assert_eq!(again.pane_set(), ws.pane_set());
    }

    #[test]
    fn corrupt_or_old_layout_falls_back() {
        assert!(WorkspaceLayout::from_json(&serde_json::json!("not an object")).is_none());
        assert!(WorkspaceLayout::from_json(&serde_json::json!([])).is_none());
        assert!(WorkspaceLayout::from_json(&serde_json::json!({ "theme": "dark" })).is_none());
        assert!(WorkspaceLayout::from_json(&serde_json::json!({
            "version": 99,
            "dock": { "surfaces": [] }
        }))
        .is_none());
        assert!(WorkspaceLayout::from_json(&serde_json::json!({
            "version": 1,
            "dock": "nope"
        }))
        .is_none());
        // Graph missing.
        let mut missing = sample_json();
        missing["dock"] = serde_json::to_value(DockState::new(vec![PaneKind::Source])).unwrap();
        assert!(WorkspaceLayout::from_json(&missing).is_none());
        let fallback = WorkspaceLayout::from_prefs_value(Some(&serde_json::json!({
            "version": 2,
            "dock": {}
        })));
        assert_eq!(fallback.pane_set(), WorkspaceLayout::default().pane_set());
        let from_none = WorkspaceLayout::from_prefs_value(None);
        assert_eq!(from_none.pane_set(), WorkspaceLayout::default().pane_set());
    }

    #[test]
    fn reset_layout_restores_default_after_close() {
        let mut ws = WorkspaceLayout::default();
        ws.close_pane(PaneKind::Source);
        ws.close_pane(PaneKind::Palette);
        ws.unpin(PaneKind::Properties);
        assert!(!ws.is_listed(PaneKind::Source));
        assert!(ws.is_auto_hidden(PaneKind::Properties));
        ws.reset();
        for pane in PaneKind::ALL {
            assert!(ws.is_in_dock(pane), "reset missing {pane:?}");
            assert!(ws.is_pinned(pane));
        }
        assert!(ws.auto_hidden.is_empty());
    }

    #[test]
    fn reopen_closed_and_auto_hidden_panes() {
        let mut ws = WorkspaceLayout::default();
        ws.close_pane(PaneKind::Console);
        assert!(!ws.is_listed(PaneKind::Console));
        ws.reopen(PaneKind::Console);
        assert!(ws.is_in_dock(PaneKind::Console));
        ws.unpin(PaneKind::Records);
        assert!(ws.is_auto_hidden(PaneKind::Records));
        assert!(!ws.is_in_dock(PaneKind::Records));
        ws.reopen(PaneKind::Records);
        assert!(ws.is_in_dock(PaneKind::Records));
        assert!(!ws.is_auto_hidden(PaneKind::Records));
        assert!(ws.is_pinned(PaneKind::Records));
    }

    #[test]
    fn graph_cannot_close_or_auto_hide() {
        let mut ws = WorkspaceLayout::default();
        ws.close_pane(PaneKind::Graph);
        assert!(ws.is_in_dock(PaneKind::Graph));
        ws.unpin(PaneKind::Graph);
        assert!(ws.is_in_dock(PaneKind::Graph));
        assert!(!ws.is_auto_hidden(PaneKind::Graph));
        assert!(!PaneKind::Graph.can_close());
        assert!(PaneKind::Source.can_close());
    }

    #[test]
    fn pending_reset_and_reopen_apply() {
        let mut ws = WorkspaceLayout::default();
        ws.queue(LayoutAction::Close(PaneKind::Source));
        ws.apply_pending();
        assert!(!ws.is_listed(PaneKind::Source));
        ws.queue(LayoutAction::Reopen(PaneKind::Source));
        ws.apply_pending();
        assert!(ws.is_in_dock(PaneKind::Source));
        ws.queue(LayoutAction::Reset);
        ws.close_pane(PaneKind::Palette);
        ws.apply_pending();
        assert!(ws.is_in_dock(PaneKind::Palette));
    }

    #[test]
    fn rearranged_preset_still_has_graph_and_all_panes() {
        let ws = WorkspaceLayout::rearranged();
        assert_eq!(ws.pane_set().len(), 6);
        assert!(ws.is_in_dock(PaneKind::Graph));
        let json = ws.to_json();
        let loaded = WorkspaceLayout::from_json(&json).unwrap();
        assert_eq!(loaded.pane_set().len(), 6);
    }

    #[test]
    fn infer_edge_uses_pane_center() {
        let dock = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 800.0));
        let left = Rect::from_min_size(egui::pos2(0.0, 100.0), egui::vec2(120.0, 200.0));
        assert_eq!(
            infer_edge(Some(left), dock, DockEdge::Bottom),
            DockEdge::Left
        );
        let right = Rect::from_min_size(egui::pos2(880.0, 100.0), egui::vec2(120.0, 200.0));
        assert_eq!(
            infer_edge(Some(right), dock, DockEdge::Left),
            DockEdge::Right
        );
        let bottom = Rect::from_min_size(egui::pos2(300.0, 700.0), egui::vec2(400.0, 90.0));
        assert_eq!(
            infer_edge(Some(bottom), dock, DockEdge::Left),
            DockEdge::Bottom
        );
        assert_eq!(infer_edge(None, dock, DockEdge::Right), DockEdge::Right);
    }

    #[test]
    fn sanitize_strips_infinite_rects() {
        let mut ws = WorkspaceLayout::default();
        for (_, node) in ws.dock.iter_all_nodes_mut() {
            if let egui_dock::Node::Leaf(leaf) = node {
                leaf.rect = Rect::NOTHING;
                leaf.viewport = Rect::NOTHING;
            }
        }
        let json = ws.to_json();
        let text = serde_json::to_string(&json).unwrap();
        assert!(!text.contains("Infinity"), "{text}");
        assert!(!text.contains("NaN"), "{text}");
        let loaded = WorkspaceLayout::from_json(&json).expect("sanitized dock must load");
        assert!(loaded.is_in_dock(PaneKind::Graph));
    }

    #[test]
    fn dock_preset_parse() {
        assert_eq!(
            DockPreset::parse("rearranged"),
            Some(DockPreset::Rearranged)
        );
        assert_eq!(
            DockPreset::parse("default"),
            Some(DockPreset::SavedOrDefault)
        );
        assert!(DockPreset::parse("lanes").is_none());
    }

    #[test]
    fn titles_do_not_say_debugger() {
        for pane in PaneKind::ALL {
            let t = pane.title().to_lowercase();
            assert!(!t.contains("debugger"), "{}", pane.title());
            assert!(!t.contains("lane"), "{}", pane.title());
        }
    }
}
