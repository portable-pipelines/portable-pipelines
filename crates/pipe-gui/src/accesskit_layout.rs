//! Headless AccessKit checks for dock tree replacements.
//!
//! Replacing `DockState` in the middle of a frame left AccessKit node ids
//! pointing at widgets that were already gone (accesskit_consumer unwrap at
//! tree.rs:293). Layout actions now apply at the start of the next frame.

use accesskit_consumer::{Node, Tree, TreeChangeHandler};
use eframe::egui::{self, CentralPanel, Id, Ui};
use egui_dock::{DockArea, DockState, TabViewer};

use crate::dock::{LayoutAction, PaneKind, WorkspaceLayout};

struct SilentHandler;

impl TreeChangeHandler for SilentHandler {
    fn node_added(&mut self, _node: &Node) {}
    fn node_updated(&mut self, _old_node: &Node, _new_node: &Node) {}
    fn focus_moved(&mut self, _old_node: Option<&Node>, _new_node: Option<&Node>) {}
    fn node_removed(&mut self, _node: &Node) {}
}

struct TestTabs;

impl TabViewer for TestTabs {
    type Tab = PaneKind;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        ui.label(tab.title());
    }

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::new(("pipe-pane", tab.title()))
    }

    fn is_closeable(&self, tab: &Self::Tab) -> bool {
        tab.can_close()
    }
}

fn raw_input() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    }
}

fn draw_dock(ui: &mut Ui, dock: &mut DockState<PaneKind>) {
    DockArea::new(dock)
        .id(Id::new("pipe-dock"))
        .show_close_buttons(true)
        .show_add_buttons(false)
        .show_leaf_collapse_buttons(false)
        .show_leaf_close_all_buttons(false)
        .draggable_tabs(true)
        .tab_context_menus(true)
        .show_inside(ui, &mut TestTabs);
}

fn pump_accesskit(tree: &mut Option<Tree>, output: egui::FullOutput) {
    let update = output
        .platform_output
        .accesskit_update
        .expect("AccessKit is on; every frame must emit a tree update");
    match tree {
        None => *tree = Some(Tree::new(update, true)),
        Some(existing) => existing.update_and_process_changes(update, &mut SilentHandler),
    }
}

fn run_layout_frame(ctx: &egui::Context, layout: &mut WorkspaceLayout) -> egui::FullOutput {
    layout.apply_pending();
    ctx.run(raw_input(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            draw_dock(ui, &mut layout.dock);
        });
    })
}

#[test]
fn reset_reopen_and_pin_over_frames_keep_accesskit_valid() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut layout = WorkspaceLayout::default();
    let mut tree = None;

    for _ in 0..3 {
        pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    }
    assert!(
        tree.is_some(),
        "AccessKit tree is built after the first frames"
    );

    layout.queue(LayoutAction::Reset);
    for _ in 0..3 {
        pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    }
    for pane in PaneKind::ALL {
        assert!(layout.is_in_dock(pane), "reset missing {pane:?}");
    }

    layout.queue(LayoutAction::Close(PaneKind::Source));
    pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    assert!(!layout.is_listed(PaneKind::Source));
    layout.queue(LayoutAction::Reopen(PaneKind::Source));
    for _ in 0..3 {
        pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    }
    assert!(layout.is_in_dock(PaneKind::Source));

    layout.queue(LayoutAction::Unpin(PaneKind::Palette));
    pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    assert!(layout.is_auto_hidden(PaneKind::Palette));
    layout.queue(LayoutAction::Pin(PaneKind::Palette));
    for _ in 0..3 {
        pump_accesskit(&mut tree, run_layout_frame(&ctx, &mut layout));
    }
    assert!(layout.is_in_dock(PaneKind::Palette));
    assert!(!layout.is_auto_hidden(PaneKind::Palette));
}
