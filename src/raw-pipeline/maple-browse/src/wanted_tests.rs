use crate::wanted::WantedQueue;

fn drain(queue: &mut WantedQueue<u32>) -> Vec<u32> {
    std::iter::from_fn(|| queue.start_next()).collect()
}

#[test]
fn hands_out_keys_in_wanted_order() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([3, 1, 2]);
    assert_eq!(drain(&mut queue), vec![3, 1, 2]);
}

#[test]
fn repeated_keys_keep_their_first_rank() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([5, 6, 5, 7]);
    assert_eq!(queue.rank(&5), Some(0));
    assert_eq!(queue.rank(&7), Some(2));
    assert_eq!(drain(&mut queue), vec![5, 6, 7]);
}

#[test]
fn unwanted_queued_keys_are_dropped_before_they_start() {
    let mut queue = WantedQueue::new();
    queue.set_wanted(0..10);
    assert_eq!(queue.start_next(), Some(0));
    let dropped = queue.set_wanted(100..103);
    assert_eq!(dropped, 9, "keys 1..10 never started");
    assert_eq!(drain(&mut queue), vec![100, 101, 102]);
}

#[test]
fn started_keys_are_not_handed_out_twice() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([1, 2]);
    assert_eq!(queue.start_next(), Some(1));
    queue.set_wanted([1, 2, 3]);
    assert_eq!(drain(&mut queue), vec![2, 3]);
    assert!(queue.is_started(&1));
}

#[test]
fn scrolling_back_reorders_without_reloading() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([10, 11, 12, 13]);
    assert_eq!(queue.start_next(), Some(10));
    queue.set_wanted([13, 12, 11, 10]);
    assert_eq!(drain(&mut queue), vec![13, 12, 11]);
}

#[test]
fn forget_lets_a_wanted_key_load_again_at_its_rank() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([1, 2, 3]);
    assert_eq!(drain(&mut queue), vec![1, 2, 3]);
    queue.forget(&2);
    assert!(queue.has_pending());
    assert_eq!(queue.start_next(), Some(2));
    assert_eq!(queue.start_next(), None);
}

#[test]
fn forget_of_an_unknown_key_changes_nothing() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([1]);
    queue.forget(&9);
    assert_eq!(drain(&mut queue), vec![1]);
}

#[test]
fn forget_unwanted_clears_only_keys_outside_the_list() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([1, 2]);
    drain(&mut queue);
    queue.set_wanted([2, 3]);
    assert_eq!(queue.forget_unwanted(), vec![1]);
    assert!(!queue.is_started(&1));
    assert!(queue.is_started(&2));
}

#[test]
fn pending_lists_unstarted_wanted_keys_best_first() {
    let mut queue = WantedQueue::new();
    queue.set_wanted([4, 5, 6]);
    queue.start_next();
    let pending: Vec<u32> = queue.pending().copied().collect();
    assert_eq!(pending, vec![5, 6]);
    assert!(queue.is_wanted(&4));
    assert!(!queue.is_wanted(&7));
}
