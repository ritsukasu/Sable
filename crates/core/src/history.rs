//! Undo and redo.
//!
//! The engine keeps whole-document snapshots rather than inverse commands.
//! Snapshots are simple and cannot drift out of step with the document, which
//! matters for an editor where a single filter touches every pixel. The cost is
//! memory, so the stack is bounded by both a step count and a byte budget and
//! drops its oldest entries first.

use crate::document::Document;

/// Default ceiling on history memory. A 4000x3000 document is about 48 MB per
/// layer snapshot, so this holds a useful depth without exhausting a laptop.
pub const DEFAULT_BUDGET_BYTES: usize = 1_024 * 1_024 * 1_024;
pub const DEFAULT_MAX_STEPS: usize = 100;

#[derive(Debug, Clone)]
struct Entry {
    label: String,
    doc: Document,
    bytes: usize,
}

#[derive(Debug, Clone)]
pub struct History {
    entries: Vec<Entry>,
    /// Index of the state currently on screen.
    cursor: usize,
    max_steps: usize,
    budget: usize,
}

fn estimate_bytes(doc: &Document) -> usize {
    doc.layers
        .iter()
        .map(|l| {
            l.pixels.data().len()
                + l.mask.as_ref().map_or(0, |m| m.data().len())
                + l.name.len()
                + 64
        })
        .sum::<usize>()
        + doc.selection.as_ref().map_or(0, |m| m.data().len())
}

impl History {
    /// Starts a history with the document's opening state as step zero.
    pub fn new(doc: &Document) -> Self {
        Self::with_limits(doc, DEFAULT_MAX_STEPS, DEFAULT_BUDGET_BYTES)
    }

    pub fn with_limits(doc: &Document, max_steps: usize, budget: usize) -> Self {
        Self {
            entries: vec![Entry {
                label: "Open".into(),
                doc: doc.clone(),
                bytes: estimate_bytes(doc),
            }],
            cursor: 0,
            max_steps: max_steps.max(1),
            budget,
        }
    }

    /// Records the document's new state under `label`.
    ///
    /// Anything that had been undone is discarded first: once you edit after
    /// undoing, the branch you abandoned is gone, which is what every editor
    /// does and what users expect.
    pub fn push(&mut self, label: impl Into<String>, doc: &Document) {
        self.entries.truncate(self.cursor + 1);
        self.entries.push(Entry {
            label: label.into(),
            doc: doc.clone(),
            bytes: estimate_bytes(doc),
        });
        self.cursor = self.entries.len() - 1;
        self.trim();
    }

    fn trim(&mut self) {
        while self.entries.len() > self.max_steps {
            self.entries.remove(0);
            self.cursor = self.cursor.saturating_sub(1);
        }
        // Always keep at least two entries so undo stays possible even when a
        // single step is larger than the whole budget.
        while self.entries.len() > 2 && self.total_bytes() > self.budget {
            self.entries.remove(0);
            self.cursor = self.cursor.saturating_sub(1);
        }
    }

    pub fn total_bytes(&self) -> usize {
        self.entries.iter().map(|e| e.bytes).sum()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.entries.len()
    }

    /// Label of the step undo would reverse.
    pub fn undo_label(&self) -> Option<&str> {
        if self.can_undo() {
            Some(self.entries[self.cursor].label.as_str())
        } else {
            None
        }
    }

    pub fn redo_label(&self) -> Option<&str> {
        if self.can_redo() {
            Some(self.entries[self.cursor + 1].label.as_str())
        } else {
            None
        }
    }

    /// Every step, oldest first, for the History panel.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.label.as_str())
    }

    pub fn undo(&mut self) -> Option<Document> {
        if !self.can_undo() {
            return None;
        }
        self.cursor -= 1;
        Some(self.entries[self.cursor].doc.clone())
    }

    pub fn redo(&mut self) -> Option<Document> {
        if !self.can_redo() {
            return None;
        }
        self.cursor += 1;
        Some(self.entries[self.cursor].doc.clone())
    }

    /// A step's document, without moving to it. This is what the History
    /// Brush paints from.
    pub fn peek(&self, index: usize) -> Option<&Document> {
        self.entries.get(index).map(|e| &e.doc)
    }

    /// Jumps straight to a step, as clicking in the History panel does.
    pub fn jump_to(&mut self, index: usize) -> Option<Document> {
        let e = self.entries.get(index)?;
        self.cursor = index;
        Some(e.doc.clone())
    }

    /// Forgets everything and restarts from `doc` (used when opening a file).
    pub fn reset(&mut self, doc: &Document) {
        *self = Self::with_limits(doc, self.max_steps, self.budget);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;

    fn doc(c: u8) -> Document {
        Document::new(4, 4, Some(Rgba::rgb(c, c, c))).unwrap()
    }

    #[test]
    fn peek_reads_a_state_without_moving_the_cursor() {
        let mut h = History::new(&doc(0));
        h.push("A", &doc(1));
        h.push("B", &doc(2));
        assert_eq!(
            h.peek(0).unwrap().layers[0].pixels.get(0, 0),
            Rgba::rgb(0, 0, 0)
        );
        assert_eq!(
            h.peek(1).unwrap().layers[0].pixels.get(0, 0),
            Rgba::rgb(1, 1, 1)
        );
        assert_eq!(h.cursor(), 2);
        assert!(h.peek(9).is_none());
    }

    #[test]
    fn a_fresh_history_cannot_undo() {
        let h = History::new(&doc(0));
        assert!(!h.can_undo());
        assert!(!h.can_redo());
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn undo_and_redo_walk_the_stack() {
        let mut h = History::new(&doc(0));
        h.push("Fill", &doc(1));
        h.push("Blur", &doc(2));
        assert_eq!(h.undo_label(), Some("Blur"));

        let d = h.undo().unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::rgb(1, 1, 1));
        let d = h.undo().unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::rgb(0, 0, 0));
        assert!(!h.can_undo());

        let d = h.redo().unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::rgb(1, 1, 1));
    }

    #[test]
    fn editing_after_an_undo_drops_the_redo_branch() {
        let mut h = History::new(&doc(0));
        h.push("A", &doc(1));
        h.push("B", &doc(2));
        h.undo();
        assert!(h.can_redo());
        h.push("C", &doc(3));
        assert!(!h.can_redo(), "the abandoned branch must be gone");
        assert_eq!(h.labels().collect::<Vec<_>>(), vec!["Open", "A", "C"]);
    }

    #[test]
    fn the_step_limit_drops_the_oldest_entries() {
        let mut h = History::with_limits(&doc(0), 3, usize::MAX);
        for i in 1..=5u8 {
            h.push(format!("step {i}"), &doc(i));
        }
        assert_eq!(h.len(), 3);
        assert_eq!(
            h.labels().collect::<Vec<_>>(),
            vec!["step 3", "step 4", "step 5"]
        );
        // The cursor must still point at the newest state.
        assert_eq!(h.cursor(), 2);
        assert!(!h.can_redo());
    }

    #[test]
    fn the_byte_budget_also_trims_but_keeps_undo_possible() {
        // A budget far smaller than one snapshot.
        let mut h = History::with_limits(&doc(0), 100, 1);
        for i in 1..=4u8 {
            h.push(format!("step {i}"), &doc(i));
        }
        assert_eq!(h.len(), 2, "one undo step is always kept");
        assert!(h.can_undo());
    }

    #[test]
    fn jump_to_moves_the_cursor_and_rejects_bad_indices() {
        let mut h = History::new(&doc(0));
        h.push("A", &doc(1));
        h.push("B", &doc(2));
        let d = h.jump_to(0).unwrap();
        assert_eq!(d.layers[0].pixels.get(0, 0), Rgba::rgb(0, 0, 0));
        assert!(h.can_redo());
        assert!(h.jump_to(99).is_none());
        assert_eq!(h.cursor(), 0, "a failed jump must not move the cursor");
    }

    #[test]
    fn reset_starts_over() {
        let mut h = History::new(&doc(0));
        h.push("A", &doc(1));
        h.reset(&doc(9));
        assert_eq!(h.len(), 1);
        assert!(!h.can_undo());
    }
}
