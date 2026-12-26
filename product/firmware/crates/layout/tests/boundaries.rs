// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The header's and the range's bounds at their boundaries (the item 33 boundary sweep,
//! tools/boundary_mut.py): each at the value, one below and one above, so that a flipped
//! comparison fails here. This crate's own tests never built a header before; the image check
//! was only exercised from g7250-update.

use g7250_layout::header::{self, Header, Invalid, Kind, HEADER_LEN};
use g7250_layout::{Range, Slot, HEADER_OFFSET};

const RAM: Range = Range::new(0x2400_0000, 0x2402_0000);

/// A sealed application image for slot A of `len` bytes, with stack pointer `sp`.
fn image(len: usize, sp: u32, revision: &str) -> Vec<u8> {
    let region = Slot::A.range();
    let mut v: Vec<u8> = (0..len).map(|i| (i as u8).wrapping_mul(29)).collect();
    v[0..4].copy_from_slice(&sp.to_le_bytes());
    v[4..8].copy_from_slice(&(region.start + 0x501).to_le_bytes());
    let h = header::to_bytes(&Header::unsealed(Kind::Application, region.start, header::version(1, 0, 1), false, revision));
    let o = HEADER_OFFSET as usize;
    v[o..o + HEADER_LEN].copy_from_slice(&h);
    header::seal(&mut v).unwrap();
    v
}

fn check(v: &[u8]) -> Result<Header, Invalid> {
    header::validate(v, Kind::Application, Slot::A.range(), RAM)
}

#[test]
fn the_header_round_trips_its_revision_up_to_16_bytes_and_parses_from_exactly_its_length() {
    // The revision text: 16 bytes kept whole, a 17th dropped, a shorter one NUL padded.
    let h = |r: &str| Header::parse(&header::to_bytes(&Header::unsealed(Kind::Application, 0x0804_0000, 1, false, r))).unwrap().revision;
    assert_eq!(&h("abcdefghijklmnop"), b"abcdefghijklmnop");
    assert_eq!(&h("abcdefghijklmnopq"), b"abcdefghijklmnop");
    assert_eq!(&h("ab"), b"ab\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
    // parse: exactly HEADER_LEN bytes are a header; one fewer is none.
    let b = header::to_bytes(&Header::unsealed(Kind::Application, 0x0804_0000, 1, false, "x"));
    assert!(Header::parse(&b).is_some());
    assert!(Header::parse(&b[..HEADER_LEN - 1]).is_none());
}

#[test]
fn the_image_check_and_seal_at_their_length_and_vector_bounds() {
    let region = Slot::A.range();
    let min = HEADER_OFFSET as usize + HEADER_LEN;
    // seal: an image of exactly its vectors and header is sealed; one byte short is NoHeader.
    assert!(header::seal(&mut image(min, RAM.end, "r")[..]).is_ok());
    let mut short = vec![0u8; min - 1];
    assert_eq!(header::seal(&mut short), Err(Invalid::NoHeader));
    // The recorded length: exactly the header's end, and exactly the slot, are good.
    assert!(check(&image(min, RAM.end, "r")).is_ok(), "the shortest image");
    assert!(check(&image(region.len() as usize, RAM.end, "r")).is_ok(), "an image filling its slot");
    // A recorded length one byte over the bytes given is BadLength.
    let mut v = image(4096, RAM.end, "r");
    let at = HEADER_OFFSET as usize + header::LENGTH_FIELD;
    v[at..at + 4].copy_from_slice(&4097u32.to_le_bytes());
    assert_eq!(check(&v).err(), Some(Invalid::BadLength));
    // The initial stack pointer: the top of RAM is good, its start (an empty stack below RAM) is
    // not, nor is one word above the top.
    assert!(check(&image(4096, RAM.end, "r")).is_ok());
    assert_eq!(check(&image(4096, RAM.start, "r")).err(), Some(Invalid::BadVector));
    assert!(check(&image(4096, RAM.start + 4, "r")).is_ok());
    assert_eq!(check(&image(4096, RAM.end + 4, "r")).err(), Some(Invalid::BadVector));
}

#[test]
fn a_range_is_empty_at_start_equals_end_and_a_span_touching_it_does_not_overlap() {
    assert!(Range::new(0x100, 0x100).is_empty());
    assert!(!Range::new(0x100, 0x101).is_empty());
    let r = Range::new(0x1000, 0x2000);
    // A span ending exactly at the range's start, or starting exactly at its end: no overlap.
    assert!(!r.overlaps_span(0x0F00, 0x100));
    assert!(r.overlaps_span(0x0F00, 0x101));
    assert!(!r.overlaps_span(0x2000, 0x10));
    assert!(r.overlaps_span(0x1FFF, 1));
}
