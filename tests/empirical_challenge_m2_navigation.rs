//! Adversarial Empirical Challenge Suite for Milestone 2: Navigation Math.

#[path = "support/m2_fixtures.rs"]
mod m2_fixtures;
#[path = "support/m2_presentation.rs"]
mod presentation;

use m2_fixtures::widgets::{next_index, prev_index};
pub use m2_fixtures::{account, quota, session};

#[test]
fn test_adv_navigation_empty_lists() {
    let test_indices = [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(100),
        Some(1_000_000),
        Some(usize::MAX - 1),
        Some(usize::MAX),
    ];

    for idx in test_indices {
        assert_eq!(next_index(idx, 0), 0, "next_index failed for {idx:?}");
        assert_eq!(prev_index(idx, 0), 0, "prev_index failed for {idx:?}");
    }
}

#[test]
fn test_adv_navigation_single_element_list() {
    for idx in [None, Some(0), Some(1), Some(999), Some(usize::MAX)] {
        assert_eq!(next_index(idx, 1), 0);
        assert_eq!(prev_index(idx, 1), 0);
    }
}

#[test]
fn test_adv_navigation_out_of_bounds_recovery() {
    let total = 3;
    for idx in [Some(3), Some(4), Some(100), Some(usize::MAX)] {
        assert_eq!(next_index(idx, total), 0);
        assert_eq!(prev_index(idx, total), 2);
    }
}

#[test]
fn test_adv_navigation_full_bidirectional_cycles() {
    let total = 7;

    let mut current = Some(0);
    for expected in [1, 2, 3, 4, 5, 6, 0, 1] {
        current = Some(next_index(current, total));
        assert_eq!(current, Some(expected));
    }

    current = Some(0);
    for expected in [6, 5, 4, 3, 2, 1, 0, 6, 5] {
        current = Some(prev_index(current, total));
        assert_eq!(current, Some(expected));
    }

    assert_eq!(next_index(None, total), 0);
    assert_eq!(prev_index(None, total), 6);
}

#[test]
fn test_adv_navigation_large_lists_and_overflow_safety() {
    let large_total = 1_000_000;
    assert_eq!(next_index(Some(999_998), large_total), 999_999);
    assert_eq!(next_index(Some(999_999), large_total), 0);
    assert_eq!(prev_index(Some(0), large_total), 999_999);
    assert_eq!(prev_index(Some(999_999), large_total), 999_998);

    let max_total = usize::MAX;
    let max_idx = max_total - 1;
    assert_eq!(next_index(Some(max_idx - 1), max_total), max_idx);
    assert_eq!(next_index(Some(max_idx), max_total), 0);
    assert_eq!(next_index(Some(usize::MAX), max_total), 0);
    assert_eq!(prev_index(Some(0), max_total), max_idx);
    assert_eq!(prev_index(Some(max_idx), max_total), max_idx - 1);
    assert_eq!(prev_index(Some(usize::MAX), max_total), max_idx);
    assert_eq!(prev_index(None, max_total), max_idx);
}

#[test]
fn test_adv_navigation_fuzzing_invariants() {
    let totals = [
        0,
        1,
        2,
        3,
        5,
        10,
        100,
        1000,
        65535,
        usize::MAX - 1,
        usize::MAX,
    ];
    let indices = [
        None,
        Some(0),
        Some(1),
        Some(2),
        Some(99),
        Some(100),
        Some(101),
        Some(65534),
        Some(65535),
        Some(65536),
        Some(usize::MAX / 2),
        Some(usize::MAX - 2),
        Some(usize::MAX - 1),
        Some(usize::MAX),
    ];

    for &tot in &totals {
        for &idx in &indices {
            let next = next_index(idx, tot);
            let prev = prev_index(idx, tot);
            if tot == 0 {
                assert_eq!(next, 0);
                assert_eq!(prev, 0);
            } else {
                assert!(next < tot, "next_index({idx:?}, {tot}) = {next} >= {tot}");
                assert!(prev < tot, "prev_index({idx:?}, {tot}) = {prev} >= {tot}");
            }
        }
    }
}
