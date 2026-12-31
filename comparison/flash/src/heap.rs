//! A small allocator for one thread. It counts the bytes that the program asks for.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::null_mut;

const SIZE: usize = 256 * 1024;

struct State {
    /// The free blocks of each size. Each size is a power of two.
    free: [*mut u8; 32],
    next: usize,
    used: usize,
    largest: usize,
}

#[repr(C, align(8))]
struct Heap {
    area: UnsafeCell<[u8; SIZE]>,
    state: UnsafeCell<State>,
}

// SAFETY: The program has one thread and no interrupt.
unsafe impl Sync for Heap {}

#[global_allocator]
static HEAP: Heap = Heap {
    area: UnsafeCell::new([0; SIZE]),
    state: UnsafeCell::new(State {
        free: [null_mut(); 32],
        next: 0,
        used: 0,
        largest: 0,
    }),
};

/// The largest number of bytes in use at one time.
#[allow(dead_code)] // The program `size` does not use it.
pub fn largest() -> usize {
    // SAFETY: No other reference exists: see `Sync`.
    unsafe { (*HEAP.state.get()).largest }
}

fn class(layout: Layout) -> usize {
    let size = layout.size().max(layout.align()).max(8);
    size.next_power_of_two().trailing_zeros() as usize
}

// SAFETY: A block comes from the area one time, or from the list of its size. The area is the first
// field, and `Heap` has an alignment of 8. Each block starts at a multiple of 8, and `alloc` refuses
// a larger alignment.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() > 8 {
            return null_mut();
        }
        // SAFETY: No other reference exists: see `Sync`.
        let state = unsafe { &mut *self.state.get() };
        let class = class(layout);
        let mut block = state.free[class];
        if block.is_null() {
            if state.next + (1 << class) > SIZE {
                return null_mut();
            }
            // SAFETY: The test above keeps the block in the area.
            block = unsafe { self.area.get().cast::<u8>().add(state.next) };
            state.next += 1 << class;
        } else {
            // SAFETY: `dealloc` wrote the next free block there.
            state.free[class] = unsafe { block.cast::<*mut u8>().read() };
        }
        state.used += layout.size();
        state.largest = state.largest.max(state.used);
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: No other reference exists: see `Sync`.
        let state = unsafe { &mut *self.state.get() };
        let class = class(layout);
        // SAFETY: The block is free, and it has at least 8 bytes.
        unsafe { block.cast::<*mut u8>().write(state.free[class]) };
        state.free[class] = block;
        state.used -= layout.size();
    }
}
