use crate::budget::DecodedBudget;
use crate::budget::ViewId;

const GRID: ViewId = ViewId(1);
const FILMSTRIP: ViewId = ViewId(2);

#[test]
fn evicts_least_recently_used_by_bytes() {
    let mut budget = DecodedBudget::new(300);
    budget.insert("a", (), 100);
    budget.insert("b", (), 100);
    budget.insert("c", (), 100);
    budget.get(&"a");
    let evicted = budget.insert("d", (), 100);
    assert_eq!(evicted, vec!["b"]);
    assert_eq!(budget.used_bytes(), 300);
}

#[test]
fn a_large_entry_evicts_as_many_as_it_needs() {
    let mut budget = DecodedBudget::new(300);
    budget.insert("a", (), 100);
    budget.insert("b", (), 100);
    budget.insert("c", (), 100);
    assert_eq!(budget.insert("big", (), 250), vec!["a", "b", "c"]);
    assert_eq!(budget.len(), 1);
}

#[test]
fn pinned_entries_are_never_evicted() {
    let mut budget = DecodedBudget::new(200);
    budget.insert("on-screen", (), 100);
    budget.set_pins(GRID, ["on-screen"]);
    budget.insert("b", (), 100);
    let evicted = budget.insert("c", (), 100);
    assert_eq!(evicted, vec!["b"]);
    assert!(budget.peek(&"on-screen").is_some());
}

#[test]
fn stays_over_budget_rather_than_evict_what_is_on_screen() {
    let mut budget = DecodedBudget::new(150);
    budget.set_pins(GRID, ["a", "b"]);
    budget.insert("a", (), 100);
    let evicted = budget.insert("b", (), 100);
    assert!(evicted.is_empty());
    assert_eq!(budget.used_bytes(), 200);
    let evicted = budget.set_pins(GRID, ["b"]);
    assert_eq!(evicted, vec!["a"]);
    assert_eq!(budget.used_bytes(), 100);
}

#[test]
fn pins_are_per_view_and_replaced_wholesale() {
    let mut budget: DecodedBudget<&str, ()> = DecodedBudget::new(100);
    budget.set_pins(GRID, ["shared", "grid-only"]);
    budget.set_pins(FILMSTRIP, ["shared"]);
    budget.set_pins(GRID, ["other"]);
    assert!(budget.is_pinned(&"shared"));
    assert!(!budget.is_pinned(&"grid-only"));
    budget.drop_view(FILMSTRIP);
    assert!(!budget.is_pinned(&"shared"));
    assert!(budget.is_pinned(&"other"));
}

#[test]
fn trim_unpinned_keeps_the_screen() {
    let mut budget = DecodedBudget::new(1_000);
    budget.insert("a", (), 10);
    budget.insert("b", (), 10);
    budget.set_pins(GRID, ["b"]);
    assert_eq!(budget.trim_unpinned(), vec!["a"]);
    assert_eq!(budget.len(), 1);
}

#[test]
fn replacing_a_value_updates_its_bytes() {
    let mut budget = DecodedBudget::new(1_000);
    budget.insert("a", 1, 10);
    budget.insert("a", 2, 40);
    assert_eq!(budget.used_bytes(), 40);
    assert_eq!(budget.peek(&"a"), Some(&2));
    assert_eq!(budget.remove(&"a"), Some(2));
    assert!(budget.is_empty());
}

#[test]
fn peek_does_not_refresh_age() {
    let mut budget = DecodedBudget::new(200);
    budget.insert("a", (), 100);
    budget.insert("b", (), 100);
    let _ = budget.peek(&"a");
    assert_eq!(budget.insert("c", (), 100), vec!["a"]);
}
