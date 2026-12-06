use std::sync::atomic::AtomicU64;

use super::*;

#[test]
fn a_range_at_the_edge_of_the_format() {
    let shared = Shared::new(1, 2, 3);
    assert_eq!(shared.next(), START);
    assert_eq!(shared.reserve(10).unwrap(), START);
    assert_eq!(shared.reserve(5).unwrap(), START + 10);
    assert_eq!(shared.next(), START + 15);

    // A range whose end is the largest offset is given; one past it is
    // refused, `next` left as it was.
    let near = AtomicU64::new(LIMIT - 10);
    assert_eq!(reserve(&near, 10, LIMIT).unwrap(), LIMIT - 10);
    assert_eq!(near.load(Ordering::Relaxed), LIMIT);
    let near = AtomicU64::new(LIMIT - 10);
    let error = reserve(&near, 11, LIMIT).unwrap_err();
    assert_eq!(error.sqlstate(), "54000");
    assert_eq!(near.load(Ordering::Relaxed), LIMIT - 10);
    // The whole of a limit from 0, which a first read of any other value
    // would refuse before the compare-and-swap could correct it.
    assert_eq!(reserve(&AtomicU64::new(0), 10, 10).unwrap(), 0);
    // A length that would wrap is refused, not wrapped.
    let error = shared.reserve(u64::MAX).unwrap_err();
    assert_eq!(error.sqlstate(), "54000");
    assert_eq!(shared.next(), START + 15);
}

#[test]
fn the_size_of_a_piece() {
    assert_eq!(Shared::size(0), Some(33));
    assert_eq!(Shared::size(10), Some(43));
    assert_eq!(Shared::size(PATH_LIMIT), Some(33 + PATH_LIMIT));
    assert_eq!(Shared::size(PATH_LIMIT + 1), None);
    assert_eq!(Shared::size(usize::MAX), None);
    let shared = Shared::new(7, 8, 9);
    assert_eq!((shared.device, shared.inode, shared.path_len), (7, 8, 9));
}

#[test]
fn ranges_of_several_threads_cover_the_file() {
    let shared = Shared::new(0, 0, 0);
    let ranges: Vec<(u64, u64)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..=4u64)
            .map(|t| {
                let shared = &shared;
                scope.spawn(move || {
                    (0..1000u64)
                        .map(|i| {
                            let len = (t * 7 + i) % 13 + 1;
                            (shared.reserve(len).unwrap(), len)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    });
    assert_eq!(covered(ranges), Some(shared.next()));
}

/// The end of ranges of `(start, len)` that cover `[START, end)` without a
/// gap or an overlap, or none.
pub(super) fn covered(mut ranges: Vec<(u64, u64)>) -> Option<u64> {
    ranges.sort_unstable();
    ranges.iter().try_fold(START, |end, &(start, len)| {
        (start == end).then_some(start + len)
    })
}

#[test]
fn covered_finds_gaps_and_overlaps() {
    assert_eq!(covered(vec![]), Some(START));
    assert_eq!(covered(vec![(START + 3, 2), (START, 3)]), Some(START + 5));
    assert_eq!(covered(vec![(START, 3), (START + 4, 2)]), None);
    assert_eq!(covered(vec![(START, 3), (START + 2, 2)]), None);
    assert_eq!(covered(vec![(START + 1, 3)]), None);
}
