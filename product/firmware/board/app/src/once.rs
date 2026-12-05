// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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

impl<T> Once<T> {
    pub const fn new() -> Self {
        Once { taken: AtomicBool::new(false), v: UnsafeCell::new(MaybeUninit::uninit()) }
    }

    /// Moves `v` in and returns the only reference to it. A second call is a stop (A3.6).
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
