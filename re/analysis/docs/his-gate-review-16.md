# HIS gate review 16 — his/next-tx b2bab06d (HIS 40: CH394 port unreachable)

Scope: `git diff 3ea62df5 b2bab06d -- his`: `his/40-ethernet.md` (+4).
3ea62df5 is status-only (`README.md`, `ROADMAP.md`, `his/README.md` name
1a0f173 and review 15) and needs no review.

Checked against CH394DS1 V1.2 (the review 11 copy, `.work/ch394/`):

| Claim | CH394DS1 V1.2 | Result |
| --- | --- | --- |
| GINT bit 6 UNREACH, RW1Z | §7.1.7, table 7-2, pp11–12 | matches |
| enabled by GINTE bit 6 | §7.1.8, p12 | matches (the line cites only §7.1.7; see the nit) |
| UNIP 0x0028–0x002B, RO | §7.1.13, p13; table 6-1, p7 | matches |
| UNPORT 0x002C–0x002D, RO | §7.1.14, p13; table 6-1, p7 | matches |

- **No stock behaviour.** The line is a register layout from the datasheet,
  and the W5500 comparison is marked as ours, as elsewhere in HIS 40.
  Nothing describes what the stock image does with the bit.
- **The tag is right:** VERIFIED (datasheet).
- **Safety:** under 0023 and 0025, not touched.

Nit, no change needed: GINTE bit 6 is in §7.1.8 (p12). Since p12 is already
cited, a reader finds it.

The leak check reports six 64-hex findings on his/next-tx. They were in
the files before this commit, and his/next-tx has no `tools/leak-allow.txt`.
That belongs to the coordinator's narrow-exception item (review 12, the
manifest flag), not to this commit.

**CLEARED** at b2bab06d for his/next.
