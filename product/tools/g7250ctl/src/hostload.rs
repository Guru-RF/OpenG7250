// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The host's own load, for a timing STOP: a rate measured on a busy host (or with an emulator
//! on it) can fall short for the host's reasons, not the radio's.

/// The 1-minute load average, where the system gives one (`getloadavg`, Unix).
#[cfg(unix)]
pub fn load1() -> Option<f64> {
    unsafe extern "C" {
        fn getloadavg(loadavg: *mut f64, nelem: std::ffi::c_int) -> std::ffi::c_int;
    }
    let mut l = [0f64; 1];
    // SAFETY: getloadavg writes at most `nelem` (1) doubles into the buffer given, which holds 1.
    let n = unsafe { getloadavg(l.as_mut_ptr(), 1) };
    (n == 1).then_some(l[0])
}

#[cfg(not(unix))]
pub fn load1() -> Option<f64> {
    None
}

/// `host load 11.7 (1 min) on 12 logical cores`, or what is not known.
pub fn text() -> String {
    let cores = std::thread::available_parallelism().map(|n| n.get().to_string()).unwrap_or_else(|_| "?".into());
    match load1() {
        Some(l) => format!("host load {l:.1} (1 min) on {cores} logical cores"),
        None => format!("host load not known, {cores} logical cores"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(unix)]
    fn load_is_read() {
        let l = super::load1().expect("getloadavg");
        assert!(l >= 0.0 && l.is_finite());
        assert!(super::text().starts_with("host load ") && super::text().contains(" logical cores"));
    }
}
