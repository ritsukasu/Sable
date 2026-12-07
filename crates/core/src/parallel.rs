//! Spreads row-by-row work over the machine's cores with nothing but the
//! standard library. Each row is written by exactly one thread, so the
//! result never depends on how many cores there are.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};

static SERIAL: AtomicBool = AtomicBool::new(false);

/// Makes every later call run on the calling thread. Used to check that
/// threading never changes a result.
pub fn force_serial(on: bool) {
    SERIAL.store(on, Ordering::Relaxed);
}

/// Pictures smaller than this are not worth the cost of starting threads.
const MIN_PARALLEL_ITEMS: usize = 64 * 1024;

/// Calls `f(row_index, row)` for every `row_len`-long row of `data`.
pub fn rows_mut<T: Send>(data: &mut [T], row_len: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if row_len == 0 || data.is_empty() {
        return;
    }
    let rows = data.len() / row_len;
    let workers = std::thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1)
        .min(rows)
        .min(16);
    if workers <= 1 || data.len() < MIN_PARALLEL_ITEMS || SERIAL.load(Ordering::Relaxed) {
        for (y, row) in data.chunks_exact_mut(row_len).enumerate() {
            f(y, row);
        }
        return;
    }
    let per = rows.div_ceil(workers);
    std::thread::scope(|scope| {
        for (band, chunk) in data.chunks_mut(per * row_len).enumerate() {
            let f = &f;
            scope.spawn(move || {
                for (i, row) in chunk.chunks_exact_mut(row_len).enumerate() {
                    f(band * per + i, row);
                }
            });
        }
    });
}

/// Writes one RGBA pixel into a row of bytes.
#[inline]
pub fn put(row: &mut [u8], x: usize, rgba: [u8; 4]) {
    row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_visited_once_with_its_own_index() {
        for (rows, len) in [(1usize, 5usize), (7, 3), (300, 400), (1000, 100)] {
            let mut data = vec![0u32; rows * len];
            rows_mut(&mut data, len, |y, row| {
                for v in row.iter_mut() {
                    *v += y as u32 + 1;
                }
            });
            for (y, row) in data.chunks(len).enumerate() {
                assert!(row.iter().all(|v| *v == y as u32 + 1), "row {y} of {rows}");
            }
        }
    }

    #[test]
    fn empty_input_and_zero_width_do_nothing() {
        rows_mut::<u8>(&mut [], 4, |_, _| panic!("no rows"));
        rows_mut(&mut [1u8, 2], 0, |_, _| panic!("no rows"));
    }
}
