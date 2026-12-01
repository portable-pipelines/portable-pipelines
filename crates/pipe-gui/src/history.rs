//! Undo and redo for graph edits and committed Source / Properties changes.

/// How many committed steps to keep.
pub const HISTORY_CAP: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryStep<S> {
    pub label: String,
    pub before: S,
    pub after: S,
}

#[derive(Debug, Clone)]
pub struct EditHistory<S> {
    past: Vec<HistoryStep<S>>,
    future: Vec<HistoryStep<S>>,
}

impl<S> Default for EditHistory<S> {
    fn default() -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
        }
    }
}

impl<S: PartialEq + Clone> EditHistory<S> {
    pub fn push(&mut self, label: String, before: S, after: S) {
        if before == after {
            return;
        }
        self.past.push(HistoryStep {
            label,
            before,
            after,
        });
        if self.past.len() > HISTORY_CAP {
            let extra = self.past.len() - HISTORY_CAP;
            self.past.drain(0..extra);
        }
        self.future.clear();
    }

    pub fn undo(&mut self) -> Option<(String, S)> {
        let step = self.past.pop()?;
        let label = step.label.clone();
        let before = step.before.clone();
        self.future.push(step);
        Some((label, before))
    }

    pub fn redo(&mut self) -> Option<(String, S)> {
        let step = self.future.pop()?;
        let label = step.label.clone();
        let after = step.after.clone();
        self.past.push(step);
        Some((label, after))
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.past.last().map(|s| s.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.future.last().map(|s| s.label.as_str())
    }

    pub fn len(&self) -> usize {
        self.past.len()
    }

    pub fn redo_len(&self) -> usize {
        self.future.len()
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditShortcut {
    Undo,
    Redo,
}

/// Map a key event to undo/redo. Text fields keep Ctrl/Cmd+Z and Y.
pub fn edit_shortcut(
    command: bool,
    shift: bool,
    z: bool,
    y: bool,
    text_focused: bool,
) -> Option<EditShortcut> {
    if text_focused || !command {
        return None;
    }
    if z && shift {
        return Some(EditShortcut::Redo);
    }
    if z {
        return Some(EditShortcut::Undo);
    }
    if y {
        return Some(EditShortcut::Redo);
    }
    None
}

pub fn undo_shortcut_text() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘Z"
    } else {
        "Ctrl+Z"
    }
}

pub fn redo_shortcut_text() -> &'static str {
    if cfg!(target_os = "macos") {
        "⇧⌘Z"
    } else {
        "Ctrl+Y"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_edit_clears_redo() {
        let mut h = EditHistory::default();
        h.push("Connect".into(), "a", "b");
        h.undo();
        assert!(h.can_redo());
        h.push("Delete".into(), "a", "c");
        assert!(!h.can_redo());
        assert_eq!(h.undo_label(), Some("Delete"));
    }

    #[test]
    fn cap_drops_oldest() {
        let mut h = EditHistory::default();
        for i in 0..(HISTORY_CAP + 5) {
            h.push(format!("e{i}"), i, i + 1);
        }
        assert_eq!(h.len(), HISTORY_CAP);
        assert_eq!(h.undo_label(), Some("e104"));
    }

    #[test]
    fn keys_are_not_stolen_from_a_text_field() {
        assert_eq!(edit_shortcut(true, false, true, false, true), None);
        assert_eq!(
            edit_shortcut(true, false, true, false, false),
            Some(EditShortcut::Undo)
        );
        assert_eq!(
            edit_shortcut(true, false, false, true, false),
            Some(EditShortcut::Redo)
        );
        assert_eq!(
            edit_shortcut(true, true, true, false, false),
            Some(EditShortcut::Redo)
        );
        assert_eq!(edit_shortcut(false, false, true, false, false), None);
    }
}
