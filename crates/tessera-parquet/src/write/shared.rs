//! The state the processes of a copy written in parallel share: a piece
//! of the `Gather`'s shared memory that hands out the ranges of the
//! temporary file, and names the file for the workers.
//!
//! ```text
//!  offset  size  field
//!  0       8     next      the first byte of the file not yet reserved
//!  8       8     device    of the temporary file
//!  16      8     inode     of the temporary file
//!  24      8     path_len  the length of the path, without its end
//!  32      n+1   path      the temporary file's path, a zero byte last
//! ```
//!
//! A process that closes a group of rows reserves the range of its body
//! with [`Shared::reserve`], which moves `next` by compare-and-swap with
//! checked arithmetic: no two ranges overlap, and once every process is
//! done they cover the file from byte 4 to the end of the last without
//! a gap. The specification `parquet-copy` holds the layout's rules.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, PROGRAM_LIMIT_EXCEEDED, Result};

/// The first byte of the file a range may take: the file's mark `PAR1`
/// comes before it.
pub const START: u64 = 4;

/// The largest offset of a Parquet file: the format counts offsets in
/// signed 64 bits.
pub const LIMIT: u64 = i64::MAX as u64;

/// The longest path a piece names, Linux's `PATH_MAX`: a longer one opens
/// on no system the copy runs on, and a worker bounds by it the length it
/// reads from shared memory.
pub const PATH_LIMIT: usize = 4096;

/// The head of the shared piece, which the path follows.
#[repr(C)]
#[derive(Debug)]
pub struct Shared {
    /// The first byte of the file not yet reserved, changed only by
    /// [`Shared::reserve`].
    next: AtomicU64,
    /// The device of the temporary file.
    pub device: u64,
    /// The inode of the temporary file.
    pub inode: u64,
    /// The length of the path, without its zero byte.
    pub path_len: u64,
}

const _: () = {
    assert!(size_of::<Shared>() == 32);
    assert!(align_of::<Shared>() == 8);
    assert!(std::mem::offset_of!(Shared, next) == 0);
    assert!(std::mem::offset_of!(Shared, device) == 8);
    assert!(std::mem::offset_of!(Shared, inode) == 16);
    assert!(std::mem::offset_of!(Shared, path_len) == 24);
};

impl Shared {
    /// The head of a piece for the file of `device` and `inode` whose
    /// path has `path_len` bytes, `next` at [`START`].
    pub fn new(device: u64, inode: u64, path_len: u64) -> Self {
        Shared {
            next: AtomicU64::new(START),
            device,
            inode,
            path_len,
        }
    }

    /// The bytes of a piece whose path has `path_len` bytes: the head,
    /// the path and its zero byte; none for a path longer than
    /// [`PATH_LIMIT`].
    pub fn size(path_len: usize) -> Option<usize> {
        (path_len <= PATH_LIMIT).then(|| size_of::<Shared>() + path_len + 1)
    }

    /// Reserves a range of `len` bytes, and gives its first byte.
    ///
    /// # Errors
    ///
    /// `54000` where the range would end past [`LIMIT`]; `next` is left as
    /// it was.
    pub fn reserve(&self, len: u64) -> Result<u64> {
        reserve(&self.next, len, LIMIT)
    }

    /// The first byte not yet reserved.
    pub fn next(&self) -> u64 {
        self.next.load(Ordering::Acquire)
    }
}

/// The word `next` a reservation moves: a piece's in production, a loom
/// atomic in the model of the reservation.
pub(crate) trait Word {
    fn load(&self) -> u64;
    fn compare_exchange_weak(&self, current: u64, new: u64) -> std::result::Result<u64, u64>;
}

impl Word for AtomicU64 {
    fn load(&self) -> u64 {
        AtomicU64::load(self, Ordering::Relaxed)
    }

    fn compare_exchange_weak(&self, current: u64, new: u64) -> std::result::Result<u64, u64> {
        AtomicU64::compare_exchange_weak(self, current, new, Ordering::AcqRel, Ordering::Relaxed)
    }
}

/// Moves `next` by `len` in one atomic step unless its end would pass
/// `limit`, and gives the range's first byte.
pub(crate) fn reserve(next: &impl Word, len: u64, limit: u64) -> Result<u64> {
    let mut old = next.load();
    loop {
        let Some(end) = end_of(old, len, limit) else {
            return Err(Error::new(
                PROGRAM_LIMIT_EXCEEDED,
                "a Parquet file holds at most 2^63 - 1 bytes",
            ));
        };
        match next.compare_exchange_weak(old, end) {
            Ok(_) => return Ok(old),
            Err(now) => old = now,
        }
    }
}

/// The end of a range of `len` bytes from `old`, where it is at most
/// `limit`.
pub(crate) fn end_of(old: u64, len: u64, limit: u64) -> Option<u64> {
    old.checked_add(len).filter(|&end| end <= limit)
}

#[cfg(test)]
mod tests;

#[cfg(all(test, loom))]
mod loom;

#[cfg(kani)]
mod proofs;
