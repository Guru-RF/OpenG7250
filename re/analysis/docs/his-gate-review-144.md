# HIS gate review 144: spec/draft bca3978f..4e89deae (0142) and fw/v2-m4 8f62d9e2..3d4f86b7

Requested by openg7250 (15 Dec). Cleared heads before: spec/draft bca3978f (review 137), fw/v2-m4 8f62d9e2 (review 143).
Gap check: each range is one commit, no merge (4e89deae on bca3978f; 3d4f86b7 on 8f62d9e2); both are the origin heads.

## Range 1: spec/draft 4e89deae (0142 accepted, (a))

New decision 0142 "DDC0 and DUC I&Q on one network bus"; B10.7 "DDC0 beside a DUC stream" items 1 to 3; B2.3 "Beside a DUC stream" (High Priority at 10 ms); B4.8 record version 1.2, 208 registers, `ddc0_keyed_max` at 0xCF; Table B8-3 stream reason 15 and its place in the order; B11.7 and Table M-6 (the keyed pause is planned); Annex X1 D35; T-B4-12, T-B5-20, new T-B5-25, T-B10-55 to -57; register-map.yaml, annex-aethersdr, CHANGELOG, checklist, traceability.

Checks:

1. Token scan hits: CH394, "one SPI bus", "about 17 MHz" (P-NET-1), "up to 62 MHz in [CH394]". All were in the spec before bca3978f (ch394-network-budget.md, his-2a38b7f-impact.md, 0004; HIS 40: 62 MHz VERIFIED, 17 MHz MEDIUM). No new hardware fact. 0xCF, 0x00CF, 0x00010002 and 0xD0 are spec record offsets and values, not hardware addresses.
2. The measured figures (bus share 0.652 and so on, 815 µs per packet, passes of 15 to 29 ms) are emulator runs of fw's own image (ek45, cited by image id 8f62d9e2 emu-ddc0, tb a2b2763e, emulator cefa4971). They are product figures, not stock-firmware behaviour, and the decision tags them as measured on the emulator. The "PC sampler" sentence states where fw's image spends its time. It names no emulator mechanism and no HIS content.
3. "The chip's header and the sequence number" (item 3): the 8-byte receive header is HIS 40 (CH394DS1 §12.2.4, VERIFIED), already behind the spec's prefix reads of 1027.
4. Safety (0023, 0025): item 1 pauses reception only, while keyed. Item 3 lets the radio read 1029 only to its sequence number while TX is not armed. No key comes before an arm (B10.2), and from the arm on the samples are read in full. Nothing moves the TX path, and no safe state is relaxed.
5. Review 138's watch item: 0142 is now in spec, so the T-EMU-BUSLOAD rows (tb a2b2763e, review 142) are backed. The watch item is closed.

## Range 2: fw/v2-m4 3d4f86b7

- net.rs: `read_hp_drained` returns whether the check ended on an empty 1029. The DDC0 slot runs after any check that ends with both sockets empty, not only after one that read nothing. `duc_want`/`duc_whole`: while `P2::duc_takes_iq` is false, a 1029 datagram is read only to `DUC_DISCARD_BYTES` (4, the sequence number), and the length is kept for the B11.3 check. The same applies on the handled-socket path.
- p2.rs: `duc_takes_iq()` (session, record tx bits 1 and 4, no update, no DUC refusal). `duc_iq` uses it.
- radio ddc.rs `DUC_DISCARD_US`; session.rs `DUC_DISCARD_BYTES = 4`; tests read_bounds.rs and forbidden.rs.

Checks:

1. Token scan hits on added lines: "8-byte and 3-byte headers" (HIS 40 receive header, VERIFIED; the frame header was already in ddc.rs) and "at 16 MHz" (fw's SPI_HZ, cleared in review 140). The register names in the nearby comment (Sn_RX_RSR and so on) sit on unchanged lines that fw already had. Nothing new.
2. The partial read with the chip moving past the rest is the mechanism fw already uses for 1027 (`HP_BYTES_USED`). It is not new hardware content and not stock behaviour.
3. Safety: the samples are dropped only where `duc_iq` drops them whole anyway, so the FIFO never takes a part-read packet (`duc_takes_iq` gates both the read size and the push). The key path and the safe state are untouched.
4. Full line: g7250-fw-m4 .work/logs/rgate-test-3d4f86b7.log (job at 3d4f86b7) has 237 "test result: ok", 0 FAILED, FULL-LINE-OK, and "rgate: ended DONE code 0".

## Verdict

Range 1: CLEARED, no findings. Cleared spec/draft head: 4e89deae. The 0142 watch item is closed.
Range 2: CLEARED, no findings. Cleared fw/v2-m4 head: 3d4f86b7. Its images are not yet reviewed and come in a later review.
