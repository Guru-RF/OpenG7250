// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A ustar archive, written by hand (no dependency): one folder entry, then the files under
//! it, owner 0, modes 0755 and 0644, one mtime for all.

use std::io;

/// The archive of `entries` (path in the folder, content) under the folder `base`.
pub fn ustar(base: &str, entries: &[(String, Vec<u8>)], mtime: u64) -> io::Result<Vec<u8>> {
    let mut v = Vec::new();
    header(&mut v, &format!("{base}/"), 0, b'5', 0o755, mtime)?;
    for (name, data) in entries {
        header(&mut v, &format!("{base}/{name}"), data.len() as u64, b'0', 0o644, mtime)?;
        v.extend_from_slice(data);
        v.resize(v.len().div_ceil(512) * 512, 0);
    }
    v.resize(v.len() + 1024, 0);
    Ok(v)
}

pub fn header(v: &mut Vec<u8>, name: &str, size: u64, kind: u8, mode: u32, mtime: u64) -> io::Result<()> {
    if name.len() > 99 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("name too long for the tar: {name}")));
    }
    let mut h = [0u8; 512];
    for (at, s) in [(0, name.to_string()), (100, format!("{mode:07o}")), (108, "0000000".into()), (116, "0000000".into()), (124, format!("{size:011o}")), (136, format!("{mtime:011o}")), (148, " ".repeat(8)), (257, "ustar".into()), (263, "00".into())] {
        h[at..at + s.len()].copy_from_slice(s.as_bytes());
    }
    h[156] = kind;
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    v.extend_from_slice(&h);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tar_header_checksum() {
        let mut v = Vec::new();
        header(&mut v, "r/info.txt", 5, b'0', 0o644, 0).unwrap();
        assert_eq!(v.len(), 512);
        let stored = u32::from_str_radix(std::str::from_utf8(&v[148..154]).unwrap(), 8).unwrap();
        let sum: u32 = v.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { *b as u32 }).sum();
        assert_eq!(stored, sum);
        assert!(header(&mut v, &"x".repeat(100), 0, b'0', 0o644, 0).is_err());
    }

    #[test]
    fn an_archive_of_two_files() {
        let t = ustar("d", &[("a.txt".into(), b"hello".to_vec()), ("b/c.txt".into(), vec![])], 1).unwrap();
        // Folder, a.txt and its one data block, b/c.txt, two end blocks.
        assert_eq!(t.len(), 512 * 6);
        assert_eq!(&t[512..519], b"d/a.txt");
        assert_eq!(&t[1024..1029], b"hello");
    }
}
