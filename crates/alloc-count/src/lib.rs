//! The system's allocator, counting each thread's allocations and the
//! bytes they ask for, so that a test sees that a call allocates nothing,
//! or no more than a bound. A test binary that links this crate allocates
//! through it; the crates under test stay free of the unsafe code an
//! allocator takes.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

std::thread_local! {
    /// The allocations this thread made.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    /// The bytes this thread's allocations asked for, all together.
    static BYTES: Cell<usize> = const { Cell::new(0) };
}

/// The system's allocator, counting each thread's allocations and their
/// bytes. `alloc_zeroed` and `realloc` are the trait's own, which call
/// `alloc`, so they count too: a `realloc` as an allocation of its whole
/// new size.
struct Counting;

// SAFETY: every call is the system allocator's, with the caller's
// arguments.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // A thread that is ending may no longer count; its allocations
        // are no test's.
        let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        let _ = BYTES.try_with(|bytes| bytes.set(bytes.get().saturating_add(layout.size())));
        // SAFETY: the caller's contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The allocations this thread has made so far.
pub fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

/// The bytes this thread's allocations have asked for so far, all
/// together, a reallocation counted as an allocation of its new size:
/// what a test bounds the memory a call takes by, where the count of
/// allocations cannot tell a small one from a large one.
pub fn allocated_bytes() -> usize {
    BYTES.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::{allocated_bytes, allocations};

    #[test]
    fn the_allocations_of_a_thread_are_counted() {
        let before = allocations();
        let words = std::hint::black_box(vec![0_u64; 4]);
        assert_eq!(allocations(), before + 1);
        drop(words);
    }

    /// The bytes asked for are counted, by `alloc_zeroed` and by `realloc`
    /// too, a reallocation as its whole new size.
    #[test]
    fn the_bytes_of_a_thread_are_counted() {
        let before = allocated_bytes();
        let words = std::hint::black_box(vec![0_u64; 4]);
        assert_eq!(allocated_bytes(), before + 32);
        let mut bytes = std::hint::black_box(Vec::<u8>::with_capacity(8));
        assert_eq!(allocated_bytes(), before + 32 + 8);
        bytes.reserve_exact(24);
        assert_eq!(allocated_bytes(), before + 32 + 8 + 24);
        drop((words, bytes));
    }
}
