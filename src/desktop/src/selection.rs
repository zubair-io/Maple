//! The grid's selection: a cursor (the photo the keys act from and Preview shows), an
//! anchor (where a Shift range starts) and the set of selected photos, kept separate.
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    cursor: Option<usize>,
    anchor: Option<usize>,
    chosen: BTreeSet<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extend {
    /// A plain click or arrow: the photo alone.
    Replace,
    /// Ctrl or Cmd: add or remove one photo, keeping the rest.
    Toggle,
    /// Shift: everything from the anchor to the photo.
    Range,
}

impl Selection {
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    pub fn contains(&self, index: usize) -> bool {
        self.chosen.contains(&index)
    }

    pub fn len(&self) -> usize {
        self.chosen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chosen.is_empty()
    }

    /// What a command acts on: the chosen photos, in grid order.
    pub fn targets(&self) -> Vec<usize> {
        self.chosen.iter().copied().collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn choose(&mut self, index: usize, extend: Extend) {
        match extend {
            Extend::Replace => {
                self.chosen = BTreeSet::from([index]);
                self.anchor = Some(index);
            }
            Extend::Toggle => {
                if !self.chosen.remove(&index) {
                    self.chosen.insert(index);
                }
                self.anchor = Some(index);
            }
            Extend::Range => {
                let anchor = self.anchor.unwrap_or(index);
                self.chosen = (anchor.min(index)..=anchor.max(index)).collect();
                self.anchor = Some(anchor);
            }
        }
        self.cursor = Some(index);
    }

    pub fn all(&mut self, count: usize) {
        self.chosen = (0..count).collect();
        if self.cursor.is_none() && count > 0 {
            self.cursor = Some(0);
            self.anchor = Some(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_choice_replaces_and_sets_the_anchor() {
        let mut selection = Selection::default();
        selection.choose(3, Extend::Replace);
        selection.choose(5, Extend::Replace);
        assert_eq!(selection.targets(), vec![5]);
        assert_eq!(selection.cursor(), Some(5));
    }

    #[test]
    fn shift_ranges_from_the_anchor_in_either_direction() {
        let mut selection = Selection::default();
        selection.choose(4, Extend::Replace);
        selection.choose(7, Extend::Range);
        assert_eq!(selection.targets(), vec![4, 5, 6, 7]);
        selection.choose(2, Extend::Range);
        assert_eq!(selection.targets(), vec![2, 3, 4]);
        assert_eq!(selection.cursor(), Some(2));
    }

    #[test]
    fn toggle_adds_and_removes_one_photo_and_moves_the_anchor() {
        let mut selection = Selection::default();
        selection.choose(1, Extend::Replace);
        selection.choose(3, Extend::Toggle);
        assert_eq!(selection.targets(), vec![1, 3]);
        selection.choose(1, Extend::Toggle);
        assert_eq!(selection.targets(), vec![3]);
        selection.choose(5, Extend::Range);
        assert_eq!(selection.targets(), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn select_all_keeps_an_existing_cursor() {
        let mut selection = Selection::default();
        selection.choose(2, Extend::Replace);
        selection.all(4);
        assert_eq!(selection.targets(), vec![0, 1, 2, 3]);
        assert_eq!(selection.cursor(), Some(2));
    }
}
