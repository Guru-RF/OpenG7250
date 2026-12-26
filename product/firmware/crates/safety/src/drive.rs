// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The drive cap at the key (0085 (a)): before RF, the drive the radio commands is capped
//! at the drive that P-PWR-1 maps to *L*, the forward-power limit in force for the band (A3.4c);
//! for class AM at the drive whose carrier keeps the bounds of Table A3-3 for AM. The closed loop
//! of Table A3-2 stays as the backstop.
//!
//! P-PWR-1 (drive level 0-255 to forward power, through DAC channel 1, [HIS] HIS 85) is pending
//! and in the freeze rule, so no key happens before the map exists; until then [`drive_cap`]
//! gives 0, the safe side.

use crate::limits::{AM_CARRIER_MW, ModeClass};

/// The most points a P-PWR-1 set may hold (Table P-1: k from 2 to 32).
pub const MAX_POINTS: usize = 32;

/// P-PWR-1 for one band: the forward power of a constant-envelope carrier at each drive, as
/// points (drive, mW), through which the power is linear between points. Made only by
/// [`DriveMap::new`], which refuses a map whose cap could land high (fw review M2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriveMap {
    drive: [u8; MAX_POINTS],
    mw: [u32; MAX_POINTS],
    n: usize,
}

/// A drive map that [`DriveMap::new`] refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadMap;

impl DriveMap {
    /// A map of 2 to [`MAX_POINTS`] points, drive strictly rising and power not falling. Fewer
    /// points would give every drive 0 mW and so a cap of full drive; a falling power would
    /// underflow.
    pub fn new(points: &[(u8, u32)]) -> Result<Self, BadMap> {
        if !(2..=MAX_POINTS).contains(&points.len()) || points.windows(2).any(|w| w[1].0 <= w[0].0 || w[1].1 < w[0].1) {
            return Err(BadMap);
        }
        let mut m = DriveMap { drive: [0; MAX_POINTS], mw: [0; MAX_POINTS], n: points.len() };
        for (i, &(d, w)) in points.iter().enumerate() {
            m.drive[i] = d;
            m.mw[i] = w;
        }
        Ok(m)
    }

    /// The forward power at drive `d`, mW (linear between the points; flat beyond the ends).
    pub fn power_mw(&self, d: u8) -> u32 {
        let n = self.n.min(MAX_POINTS);
        if n == 0 {
            return 0;
        }
        if d <= self.drive[0] {
            return self.mw[0];
        }
        for i in 1..n {
            let (a, wa, b, wb) = (self.drive[i - 1], self.mw[i - 1], self.drive[i], self.mw[i]);
            if d <= b {
                if b == a {
                    return wb;
                }
                return wa + ((wb as u64 - wa as u64) * (d - a) as u64 / (b - a) as u64) as u32;
            }
        }
        self.mw[n - 1]
    }

    /// The highest drive whose power is at most `mw` (0 if even drive 0 is above it); on a flat
    /// top that reaches `mw` (points of equal power, or flat beyond the last point), that top's
    /// lowest drive (0136 (a); A3.4 rule 4).
    pub fn max_drive_for(&self, mw: u32) -> u8 {
        let d = (0..=255u8).rev().find(|&d| self.power_mw(d) <= mw).unwrap_or(0);
        if self.power_mw(d) != mw {
            return d;
        }
        // Down the points at or below d while they hold the same power: a flat top's start.
        let mut low = d;
        for i in (0..self.n.min(MAX_POINTS)).rev() {
            if self.drive[i] > d {
                continue;
            }
            if self.mw[i] != mw {
                break;
            }
            low = self.drive[i];
        }
        low
    }
}

/// The drive cap at a key: with no map (P-PWR-1 pending), 0. SSB, CW, FM: the power at the drive
/// is at most *L* (PEP; for SSB the map's carrier is its PEP). AM: the carrier is at most
/// min(*L* / 4, 25 W), so that the PEP at 100 % modulation stays within *L* and the carrier within
/// 25 W (Table A3-3).
pub fn drive_cap(map: Option<&DriveMap>, l_mw: u32, class: ModeClass) -> u8 {
    let Some(m) = map else { return 0 };
    let bound = match class {
        ModeClass::Am => (l_mw / 4).min(AM_CARRIER_MW),
        ModeClass::Ssb | ModeClass::CwFm => l_mw,
    };
    m.max_drive_for(bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test map (not a measured one): 0 W at drive 0, 25 W at 128, 100 W at 255.
    fn map() -> DriveMap {
        DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap()
    }

    #[test]
    fn the_map_is_linear_between_points_and_flat_beyond() {
        let m = map();
        assert_eq!((m.power_mw(0), m.power_mw(64), m.power_mw(128), m.power_mw(255)), (0, 12_500, 25_000, 100_000));
        assert_eq!(m.max_drive_for(25_000), 128);
        assert_eq!(m.max_drive_for(100_000), 255);
        assert_eq!(m.max_drive_for(0), 0);
    }

    #[test]
    fn the_cap_keeps_l_for_every_class_and_the_am_bounds_0085() {
        let m = map();
        // L = 5 W, class CW: the cap's power is at most 5 W, and one step more is above.
        let d = drive_cap(Some(&m), 5_000, ModeClass::CwFm);
        assert!(m.power_mw(d) <= 5_000 && m.power_mw(d + 1) > 5_000, "drive {d}");
        // AM at L = 100 W: carrier at most 25 W, so the drive of 25 W.
        assert_eq!(drive_cap(Some(&m), 100_000, ModeClass::Am), 128);
        // AM at L = 40 W: carrier at most 10 W.
        let d = drive_cap(Some(&m), 40_000, ModeClass::Am);
        assert!(m.power_mw(d) <= 10_000 && m.power_mw(d + 1) > 10_000);
        // L of 100 W and more: full drive.
        assert_eq!(drive_cap(Some(&m), 100_000, ModeClass::Ssb), 255);
        // P-PWR-1 pending: 0, the safe side (no key happens before the map exists anyway).
        assert_eq!(drive_cap(None, 100_000, ModeClass::Ssb), 0);
    }

    #[test]
    fn a_map_whose_cap_could_land_high_is_refused() {
        // fw review M2: no points or one (every drive 0 mW: a cap of full drive), more than 32
        // (Table P-1's k), drive not strictly rising, power falling (an underflow).
        assert_eq!(DriveMap::new(&[]), Err(BadMap));
        assert_eq!(DriveMap::new(&[(0, 0)]), Err(BadMap));
        assert_eq!(DriveMap::new(&[(0, 0); 33]), Err(BadMap));
        assert_eq!(DriveMap::new(&[(0, 0), (0, 10)]), Err(BadMap));
        assert_eq!(DriveMap::new(&[(10, 0), (5, 10)]), Err(BadMap));
        assert_eq!(DriveMap::new(&[(0, 5_000), (255, 1_000)]), Err(BadMap));
        // The point count at its bounds (boundary mutation, m4-plan H1): 2 and 32 points of a
        // good map are taken (P-PWR-1's k), 33 are refused for their count alone ([(0, 0); 33]
        // above also fails the rising drive).
        let good: [(u8, u32); 33] = core::array::from_fn(|i| (i as u8 * 7, i as u32 * 3_000));
        assert!(DriveMap::new(&good[..2]).is_ok());
        let m32 = DriveMap::new(&good[..32]).expect("32 points");
        assert_eq!(DriveMap::new(&good), Err(BadMap), "33 points");
        // Every one of the 32 points is used: at each point its power, between two the line.
        for (d, w) in &good[..32] {
            assert_eq!(m32.power_mw(*d), *w, "drive {d}");
        }
        assert_eq!(m32.power_mw(7 * 31 + 1), 31 * 3_000, "flat beyond the last point");
        assert_eq!(m32.power_mw(7 * 30 + 3), 30 * 3_000 + 3 * 3_000 / 7);
        // Equal powers are allowed (a saturating PA): flat, no underflow.
        let m = DriveMap::new(&[(0, 0), (200, 90_000), (255, 90_000)]).unwrap();
        assert_eq!((m.power_mw(230), drive_cap(Some(&m), 50_000, ModeClass::CwFm) < 200), (90_000, true));
    }

    #[test]
    fn the_cap_is_the_highest_drive_at_or_below_l_and_on_a_flat_top_at_l_its_lowest_drive_0136() {
        // 0136 (a), A3.4 rule 4. A flat top at 90 W from drive 200 to 255.
        let m = DriveMap::new(&[(0, 0), (200, 90_000), (255, 90_000)]).unwrap();
        // L at the top's power: its lowest drive, not 255.
        assert_eq!(drive_cap(Some(&m), 90_000, ModeClass::CwFm), 200);
        // L above the top: every drive maps at or below L: the highest, 255.
        assert_eq!(drive_cap(Some(&m), 100_000, ModeClass::CwFm), 255);
        // L below the top, on the rising part: the highest drive at or below it.
        let d = drive_cap(Some(&m), 45_000, ModeClass::CwFm);
        assert!(m.power_mw(d) <= 45_000 && m.power_mw(d + 1) > 45_000, "{d}");
        // A top of several equal points, and one flat beyond the last point: its first drive.
        let m = DriveMap::new(&[(0, 0), (100, 50_000), (150, 80_000), (200, 80_000), (230, 80_000)]).unwrap();
        assert_eq!(m.max_drive_for(80_000), 150);
        let m = DriveMap::new(&[(0, 0), (180, 70_000)]).unwrap();
        assert_eq!((m.power_mw(255), m.max_drive_for(70_000)), (70_000, 180), "flat beyond the last point");
        // A rising map hitting L exactly at a point keeps that point; between points, its drive.
        let m = DriveMap::new(&[(0, 0), (128, 25_000), (255, 100_000)]).unwrap();
        assert_eq!((m.max_drive_for(25_000), m.max_drive_for(100_000)), (128, 255));
        // A flat start at 0 W: L 0 gives drive 0.
        let m = DriveMap::new(&[(0, 0), (20, 0), (255, 100_000)]).unwrap();
        assert_eq!(m.max_drive_for(0), 0);
    }
}
