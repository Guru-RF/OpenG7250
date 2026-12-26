// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A static filled once and then lent out as the only `&'static mut` to it. The network task
//! keeps its large state here and not in its future: the executor builds a task's future on the
//! stack before it moves it into the task's static, so the future's size is stack at the spawn
//! (board/check-stack.py).

use core::cell::UnsafeCell;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

pub struct Once<T> {
    taken: AtomicBool,
    v: UnsafeCell<MaybeUninit<T>>,
}

// SAFETY: `init` hands the value out once, as the only reference to it.
unsafe impl<T> Sync for Once<T> {}

// clippy::mut_from_ref (deny by default) flags any `&self -> &mut` signature, since a `&mut` built
// from data behind a shared reference is unsound. Here the `&mut` is not built from `&self`'s data:
// the value lives in an `UnsafeCell` (the one sound way to mutate through `&`), and `taken.swap`
// lets exactly one call reach it, so the reference handed out is the only one that ever exists
// (as static_cell's `StaticCell::init`, which carries the same allow). A `&mut self` API would
// need a `static mut`, which is worse. crates/layout/tests/forbidden.rs
// (`once_hands_out_its_mut_reference_once_from_an_unsafe_cell`) checks the guard before the cell
// in both functions, and that the allow stands only on them.

impl<T> Once<T> {
    pub const fn new() -> Self {
        Once { taken: AtomicBool::new(false), v: UnsafeCell::new(MaybeUninit::uninit()) }
    }

    /// Moves `v` in and returns the only reference to it. A second call is a stop (A3.6).
    #[allow(clippy::mut_from_ref)] // argued above: an UnsafeCell, handed out once
    pub fn init(&'static self, v: T) -> &'static mut T {
        if self.taken.swap(true, Ordering::AcqRel) {
            panic!();
        }
        // SAFETY: reached once (the flag above), so no other reference to the value exists.
        unsafe { (*self.v.get()).write(v) }
    }

    /// As [`Self::init`], for a value too large to be built on the stack first: `fill` must
    /// write every field of the value at the pointer it gets (a type's `init_at`).
    ///
    /// # Safety
    /// `fill` leaves a whole, valid value at the pointer.
    #[allow(clippy::mut_from_ref)] // argued above: an UnsafeCell, handed out once
    pub unsafe fn init_in_place(&'static self, fill: impl FnOnce(*mut T)) -> &'static mut T {
        if self.taken.swap(true, Ordering::AcqRel) {
            panic!();
        }
        // SAFETY: reached once, as in `init`; `fill` writes the whole value (the caller's).
        unsafe {
            let v = &mut *self.v.get();
            fill(v.as_mut_ptr());
            v.assume_init_mut()
        }
    }
}
