//! Memory for Windows: its heap makes the threads wait for each other, and the borders are drawn by several solvers at
//! once, which allocate a lot. mimalloc takes its place, for Rust and for the C++ of the solver.

use libmimalloc_sys::{mi_free, mi_malloc, mi_malloc_aligned, mi_realloc_aligned, mi_zalloc_aligned};
use std::alloc::{GlobalAlloc, Layout};
use std::ffi::c_void;

struct Memory;

#[global_allocator]
static MEMORY: Memory = Memory;

// SAFETY: mimalloc gives blocks of the size and alignment asked for, and frees them from any thread.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        unsafe { mi_malloc_aligned(l.size(), l.align()).cast() }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        unsafe { mi_zalloc_aligned(l.size(), l.align()).cast() }
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        unsafe { mi_free(p.cast()) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        unsafe { mi_realloc_aligned(p.cast(), size, l.align()).cast() }
    }
}

/// `operator new(size_t)`: the C++ runtime, linked in the program, makes its other forms from this one.
#[cfg(target_env = "gnu")]
#[unsafe(no_mangle)]
extern "C" fn _Znwy(size: usize) -> *mut c_void {
    // SAFETY: any size is accepted.
    let p = unsafe { mi_malloc(size.max(1)) };
    if p.is_null() {
        std::process::abort();
    }
    p
}

/// `operator delete(void*)`
#[cfg(target_env = "gnu")]
#[unsafe(no_mangle)]
unsafe extern "C" fn _ZdlPv(p: *mut c_void) {
    // SAFETY: the block comes from the function above, or is null.
    unsafe { mi_free(p) }
}
