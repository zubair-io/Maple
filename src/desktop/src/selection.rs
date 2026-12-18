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

    /// `shown` is the grid's order (photo indices under the filter): a range covers the
    /// photos shown between the anchor and `index`, not the hidden ones in between.
    pub fn choose(&mut self, index: usize, extend: Extend, shown: &[usize]) {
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
                let at = |photo: usize| shown.iter().position(|shown| *shown == photo);
                self.chosen = match (at(anchor), at(index)) {
                    (Some(from), Some(to)) => {
                        shown[from.min(to)..=from.max(to)].iter().copied().collect()
                    }
                    _ => BTreeSet::from([index]),
                };
                self.anchor = Some(anchor);
            }
        }
        self.cursor = Some(index);
    }

    /// A click in multi-select mode: checks or unchecks photos without moving the cursor.
    /// Shift ranges from the anchor only while the anchor is itself checked, as on the Mac.
    pub fn mark(&mut self, index: usize, extend: Extend, shown: &[usize]) {
        let cursor = self.cursor;
        let anchor_checked = self
            .anchor
            .is_some_and(|anchor| self.chosen.contains(&anchor));
        let extend = match extend {
            Extend::Range if anchor_checked => Extend::Range,
            _ => Extend::Toggle,
        };
        self.choose(index, extend, shown);
        self.cursor = cursor;
    }

    /// Checks photos again after the folder was read anew.
    pub fn check(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.chosen.extend(indices);
    }

    /// Unchecks everything, keeping the cursor.
    pub fn clear_chosen(&mut self) {
        self.chosen.clear();
        self.anchor = None;
    }

    /// Leaves multi-select mode: the checks go and the photo at the cursor is selected
    /// again, as the Mac keeps its single selection, so commands still reach it.
    pub fn leave_multi_select(&mut self) {
        self.clear_chosen();
        self.chosen.extend(self.cursor);
    }

    /// Drops chosen photos the grid no longer shows, so commands never reach hidden ones.
    /// The cursor stays, so the arrow keys still move on from where it was.
    pub fn keep_only(&mut self, shown: &[usize]) {
        let shown: std::collections::HashSet<usize> = shown.iter().copied().collect();
        self.chosen.retain(|index| shown.contains(index));
    }

    pub fn all(&mut self, shown: &[usize]) {
        self.chosen = shown.iter().copied().collect();
        if let (None, Some(&first)) = (self.cursor, shown.first()) {
            self.cursor = Some(first);
            self.anchor = Some(first);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn leaving_multi_select_selects_the_cursor_again() {
        let shown = [0, 1, 2, 3];
        let mut selection = super::Selection::default();
        selection.choose(1, super::Extend::Replace, &shown);
        selection.mark(2, super::Extend::Toggle, &shown);
        selection.mark(1, super::Extend::Toggle, &shown);
        selection.leave_multi_select();
        assert_eq!(selection.targets(), vec![1]);
        assert_eq!(selection.cursor(), Some(1));
    }

    use super::*;

    const EVERY: [usize; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

    #[test]
    fn a_plain_choice_replaces_and_sets_the_anchor() {
        let mut selection = Selection::default();
        selection.choose(3, Extend::Replace, &EVERY);
        selection.choose(5, Extend::Replace, &EVERY);
        assert_eq!(selection.targets(), vec![5]);
        assert_eq!(selection.cursor(), Some(5));
    }

    #[test]
    fn shift_ranges_from_the_anchor_in_either_direction() {
        let mut selection = Selection::default();
        selection.choose(4, Extend::Replace, &EVERY);
        selection.choose(7, Extend::Range, &EVERY);
        assert_eq!(selection.targets(), vec![4, 5, 6, 7]);
        selection.choose(2, Extend::Range, &EVERY);
        assert_eq!(selection.targets(), vec![2, 3, 4]);
        assert_eq!(selection.cursor(), Some(2));
    }

    #[test]
    fn toggle_adds_and_removes_one_photo_and_moves_the_anchor() {
        let mut selection = Selection::default();
        selection.choose(1, Extend::Replace, &EVERY);
        selection.choose(3, Extend::Toggle, &EVERY);
        assert_eq!(selection.targets(), vec![1, 3]);
        selection.choose(1, Extend::Toggle, &EVERY);
        assert_eq!(selection.targets(), vec![3]);
        selection.choose(5, Extend::Range, &EVERY);
        assert_eq!(selection.targets(), vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn select_all_keeps_an_existing_cursor() {
        let mut selection = Selection::default();
        selection.choose(2, Extend::Replace, &EVERY);
        selection.all(&[0, 1, 2, 3]);
        assert_eq!(selection.targets(), vec![0, 1, 2, 3]);
        assert_eq!(selection.cursor(), Some(2));
    }

    #[test]
    fn hidden_photos_leave_the_selection_but_the_cursor_stays() {
        let mut selection = Selection::default();
        selection.all(&EVERY);
        selection.choose(5, Extend::Toggle, &EVERY);
        selection.choose(5, Extend::Toggle, &EVERY);
        selection.keep_only(&[1, 5, 7]);
        assert_eq!(selection.targets(), vec![1, 5, 7]);
        selection.keep_only(&[1, 7]);
        assert_eq!(selection.targets(), vec![1, 7]);
        assert_eq!(selection.cursor(), Some(5));
    }

    #[test]
    fn marking_checks_without_moving_the_cursor() {
        let mut selection = Selection::default();
        selection.choose(2, Extend::Replace, &EVERY);
        selection.clear_chosen();
        selection.mark(4, Extend::Range, &EVERY);
        assert_eq!(selection.targets(), vec![4]);
        selection.mark(6, Extend::Range, &EVERY);
        assert_eq!(selection.targets(), vec![4, 5, 6]);
        selection.mark(5, Extend::Replace, &EVERY);
        assert_eq!(selection.targets(), vec![4, 6]);
        assert_eq!(selection.cursor(), Some(2));
    }

    #[test]
    fn a_range_skips_photos_the_filter_hides() {
        let mut selection = Selection::default();
        let shown = [1, 4, 6, 9];
        selection.choose(4, Extend::Replace, &shown);
        selection.choose(9, Extend::Range, &shown);
        assert_eq!(selection.targets(), vec![4, 6, 9]);
        selection.all(&shown);
        assert_eq!(selection.targets(), vec![1, 4, 6, 9]);
    }
}
