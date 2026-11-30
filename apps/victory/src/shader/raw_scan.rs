//! Bounded parallel scanning of raw DXBC signatures. Workers own disjoint
//! start offsets; the three-byte overlap only completes a boundary magic.
use std::sync::atomic::{AtomicUsize, Ordering};

const MAGIC: &[u8; 4] = b"DXBC";
const WINDOW: usize = 64 << 20;


/// Discover valid entries in ascending byte-offset order, exactly as a serial
/// scan would. Parsing always sees the original full file, not a truncated
/// worker window. Workers scan existing bytes without additional I/O.
pub(super) fn find<T: Send>(
    data: &[u8],
    workers: usize,
    parse: impl Fn(usize) -> Option<T> + Sync,
) -> Vec<T> {
    find_with_window(data, workers, WINDOW, parse)
}

fn find_with_window<T: Send>(
    data: &[u8],
    workers: usize,
    window: usize,
    parse: impl Fn(usize) -> Option<T> + Sync,
) -> Vec<T> {
    assert!(window > 0);
    let windows = data.len().div_ceil(window);
    let workers = workers.max(1).min(windows);
    if workers <= 1 {
        return memchr::memmem::find_iter(data, MAGIC)
            .filter_map(parse)
            .collect();
    }
    let next = AtomicUsize::new(0);
    let mut result = std::thread::scope(|scope| {
        let mut jobs = Vec::with_capacity(workers);
        for _ in 0..workers {
            let parse = &parse;
            let next = &next;
            jobs.push(scope.spawn(move || {
                let mut found = Vec::new();
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    if n >= windows {
                        break;
                    }
                    let start = n * window;
                    let end = start.saturating_add(window).min(data.len());
                    let overlap = end.saturating_add(MAGIC.len() - 1).min(data.len());
                    let bytes = &data[start..overlap];
                    for relative in memchr::memmem::find_iter(bytes, MAGIC) {
                        if relative >= end - start {
                            break;
                        }
                        let at = start + relative;
                        if let Some(value) = parse(at) {
                            found.push((at, value));
                        }
                    }
                }
                found
            }));
        }
        let mut found = Vec::new();
        for job in jobs {
            // A failed worker must not turn into a successful partial scan.
            found.extend(job.join().expect("raw shader scan worker panicked"));
        }
        found
    });
    result.sort_unstable_by_key(|(offset, _)| *offset);
    result.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_magic_is_found_once_and_in_order() {
        let mut data = vec![0u8; 257];
        let offsets = [0, 13, 30, 47, 64, 77, 95, 128, 159, 193, 251];
        for &at in &offsets {
            data[at..at + 4].copy_from_slice(MAGIC);
        }
        for window in [1, 2, 3, 4, 7, 16, 32, 64, 256, 1024] {
            for workers in [0, 1, 2, 4, 8, 32] {
                let found = find_with_window(&data, workers, window, Some);
                assert_eq!(found, offsets, "window={window} workers={workers}");
            }
        }
    }

    #[test]
    fn validation_can_read_past_the_worker_window_and_reject_false_matches() {
        let mut data = vec![0u8; 100];
        for at in [5, 15, 39, 95] {
            data[at..at + 4].copy_from_slice(MAGIC);
        }
        data[15 + 20] = 1;
        data[39 + 20] = 1;
        let found = find_with_window(&data, 4, 16, |at| {
            (data.get(at + 20) == Some(&1)).then_some(at)
        });
        assert_eq!(found, [15, 39]);
        assert!(find_with_window::<usize>(&[], 8, 16, Some).is_empty());
    }
}
