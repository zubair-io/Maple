use std::sync::mpsc;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use crate::loader::Delivery;
use crate::loader::Loader;

fn wait_for<K: Clone, V: Clone>(
    drain: impl Fn() -> Vec<Delivery<K, V>>,
    count: usize,
) -> Vec<Delivery<K, V>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut all: Vec<Delivery<K, V>> = Vec::new();
    while all.len() < count {
        assert!(
            Instant::now() < deadline,
            "only {} of {count} deliveries arrived",
            all.len()
        );
        all.extend(drain());
        std::thread::sleep(Duration::from_millis(2));
    }
    all
}

#[test]
fn delivers_every_wanted_key() {
    let loader = Loader::new(4, |key: &u32| Some(key * 10), || {});
    loader.set_wanted(0..50);
    let mut values: Vec<u32> = wait_for(|| loader.drain(), 50)
        .into_iter()
        .filter_map(|delivery| delivery.value)
        .collect();
    values.sort_unstable();
    assert_eq!(values, (0..50).map(|key| key * 10).collect::<Vec<u32>>());
}

#[test]
fn one_worker_loads_in_wanted_order() {
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let loader = Loader::new(
        1,
        move |key: &u32| {
            if *key == 0 {
                gate.lock().unwrap().recv().unwrap();
            }
            Some(*key)
        },
        || {},
    );
    loader.set_wanted([0]);
    std::thread::sleep(Duration::from_millis(20));
    loader.set_wanted([0, 9, 8, 7]);
    release.send(()).unwrap();
    let order: Vec<u32> = wait_for(|| loader.drain(), 4)
        .iter()
        .map(|d| d.key)
        .collect();
    assert_eq!(order, vec![0, 9, 8, 7]);
}

#[test]
fn work_scrolled_past_never_runs() {
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let ran = Arc::new(Mutex::new(Vec::new()));
    let loader = Loader::new(
        1,
        {
            let ran = Arc::clone(&ran);
            move |key: &u32| {
                ran.lock().unwrap().push(*key);
                if *key == 0 {
                    gate.lock().unwrap().recv().unwrap();
                }
                Some(())
            }
        },
        || {},
    );
    loader.set_wanted(0..100);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(loader.set_wanted([500, 501]), 99);
    release.send(()).unwrap();
    wait_for(|| loader.drain(), 3);
    assert_eq!(*ran.lock().unwrap(), vec![0, 500, 501]);
}

#[test]
fn failures_and_panics_are_delivered_as_none_and_not_retried() {
    let loader = Loader::new(
        2,
        |key: &u32| match key {
            0 => None,
            1 => panic!("decoder bug"),
            _ => Some(*key),
        },
        || {},
    );
    loader.set_wanted([0, 1, 2]);
    let mut deliveries = wait_for(|| loader.drain(), 3);
    deliveries.sort_by_key(|delivery| delivery.key);
    let values: Vec<Option<u32>> = deliveries.iter().map(|d| d.value).collect();
    assert_eq!(values, vec![None, None, Some(2)]);
    loader.set_wanted([0, 1, 2]);
    std::thread::sleep(Duration::from_millis(30));
    assert!(loader.drain().is_empty());
}

#[test]
fn forget_reloads_a_wanted_key() {
    let loader = Loader::new(1, |key: &u32| Some(*key), || {});
    loader.set_wanted([7]);
    wait_for(|| loader.drain(), 1);
    loader.forget(&7);
    assert_eq!(wait_for(|| loader.drain(), 1)[0].key, 7);
}

#[test]
fn notify_runs_after_each_delivery() {
    let notified = Arc::new(Mutex::new(0usize));
    let loader = Loader::new(2, |key: &u32| Some(*key), {
        let notified = Arc::clone(&notified);
        move || *notified.lock().unwrap() += 1
    });
    loader.set_wanted(0..5);
    wait_for(|| loader.drain(), 5);
    let deadline = Instant::now() + Duration::from_secs(5);
    while *notified.lock().unwrap() < 5 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn idle_workers_exit() {
    let loader =
        Loader::with_idle_exit(3, Duration::from_millis(20), |key: &u32| Some(*key), || {});
    loader.set_wanted(0..10);
    wait_for(|| loader.drain(), 10);
    let deadline = Instant::now() + Duration::from_secs(5);
    while loader.worker_count() > 0 {
        assert!(Instant::now() < deadline, "workers still alive");
        std::thread::sleep(Duration::from_millis(5));
    }
    loader.set_wanted(10..12);
    assert_eq!(wait_for(|| loader.drain(), 2).len(), 2);
}

#[test]
fn never_runs_more_than_max_workers_at_once() {
    let running = Arc::new(Mutex::new((0usize, 0usize)));
    let loader = Loader::new(
        3,
        {
            let running = Arc::clone(&running);
            move |key: &u32| {
                {
                    let mut counts = running.lock().unwrap();
                    counts.0 += 1;
                    counts.1 = counts.1.max(counts.0);
                }
                std::thread::sleep(Duration::from_millis(2));
                running.lock().unwrap().0 -= 1;
                Some(*key)
            }
        },
        || {},
    );
    loader.set_wanted(0..40);
    wait_for(|| loader.drain(), 40);
    assert!(running.lock().unwrap().1 <= 3);
}

#[test]
fn one_batch_starts_a_worker_per_key_up_to_the_limit() {
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let loader = Loader::new(
        4,
        move |key: &u32| {
            if *key == 0 {
                gate.lock().unwrap().recv().unwrap();
            }
            Some(*key)
        },
        || {},
    );
    loader.set_wanted([0, 1, 2, 3]);
    assert_eq!(loader.worker_count(), 4);
    let mut others: Vec<u32> = wait_for(|| loader.drain(), 3)
        .iter()
        .map(|d| d.key)
        .collect();
    others.sort_unstable();
    assert_eq!(others, vec![1, 2, 3]);
    release.send(()).unwrap();
    assert_eq!(wait_for(|| loader.drain(), 1)[0].key, 0);
}
