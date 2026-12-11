// SPDX-License-Identifier: GPL-3.0-or-later
//! Table A3-0, the transmit ranges of region 0 (0039), written out here from the spec and not
//! taken from the code's constants: the factory region's ranges (T-A1-17), and each edge inside,
//! 1 Hz beyond it outside (T-A1-65). Both edges belong to the range.

use g7250_safety::keypath::{tx_ranges, tx_state_in};

/// Table A3-0 in Hz, range 1 to 10.
const TABLE_A3_0: [(u32, u32); 10] = [
    (1_800_000, 2_000_000),
    (3_500_000, 3_900_000),
    (7_000_000, 7_200_000),
    (10_100_000, 10_150_000),
    (14_000_000, 14_350_000),
    (18_068_000, 18_168_000),
    (21_000_000, 21_450_000),
    (24_890_000, 24_990_000),
    (28_000_000, 29_700_000),
    (50_000_000, 54_000_000),
];

#[test]
fn region_0_has_the_ranges_of_table_a3_0_in_order_t_a1_17() {
    assert_eq!(tx_ranges(0), &TABLE_A3_0[..]);
}

#[test]
fn each_edge_of_every_range_is_inside_and_1_hz_beyond_it_is_outside_t_a1_65() {
    for (i, &(lo, hi)) in TABLE_A3_0.iter().enumerate() {
        let (lo, hi) = (lo as u64, hi as u64);
        assert_eq!(tx_state_in(0, lo), Some(i), "range {} lower edge", i + 1);
        assert_eq!(tx_state_in(0, hi), Some(i), "range {} upper edge", i + 1);
        assert_eq!(tx_state_in(0, lo - 1), None, "range {}: 1 Hz below", i + 1);
        assert_eq!(tx_state_in(0, hi + 1), None, "range {}: 1 Hz above", i + 1);
    }
    // A region other than 0 has no range, so nothing keys (management refuses it with 48).
    assert!(tx_ranges(1).is_empty());
    assert_eq!(tx_state_in(1, 14_100_000), None);
}
