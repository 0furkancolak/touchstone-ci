use super::*;
use crate::testing::commit_id;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

#[test]
fn map_keeps_the_order_of_the_items() {
    let doubled = map((0..50).collect(), 4, |number| number * 2);
    assert_eq!(doubled, (0..50).map(|number| number * 2).collect::<Vec<_>>());
    assert!(map(Vec::<u8>::new(), 4, |number| number).is_empty());
}

#[test]
fn slots_limit_the_work_at_once() {
    let slots = Slots::new(2);
    let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
    map((0..12).collect(), 6, |_: u32| {
        let _slot = slots.take(&StopFlag::never()).unwrap();
        most.fetch_max(running.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(5));
        running.fetch_sub(1, Ordering::SeqCst);
    });
    assert_eq!(most.load(Ordering::SeqCst), 2);
}

#[test]
fn stop_ends_the_wait_for_a_slot_or_a_commit() {
    let commit = commit_id(&"a".repeat(40));
    let (slots, claims, stop) = (Slots::new(1), Claims::default(), StopFlag::default());
    let _slot = slots.take(&stop).unwrap();
    let _claim = claims.claim(&commit, &stop).unwrap();
    assert!(slots.try_take().is_none());
    let started = Instant::now();
    thread::scope(|scope| {
        let waiting = [
            scope.spawn(|| slots.take(&stop).is_none()),
            scope.spawn(|| claims.claim(&commit, &stop).is_none()),
        ];
        thread::sleep(Duration::from_millis(20));
        stop.raise();
        assert!(waiting.into_iter().all(|thread| thread.join().unwrap()));
    });
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn released_commit_can_be_claimed_again() {
    let commit = commit_id(&"a".repeat(40));
    let claims = Claims::default();
    drop(claims.claim(&commit, &StopFlag::never()));
    assert!(claims.claim(&commit, &StopFlag::never()).is_some());
}
