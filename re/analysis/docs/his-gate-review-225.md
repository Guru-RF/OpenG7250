# HIS gate review 225: his/next 458f9882..d59fc16f (CH394 multi-register frames)

Requested by openg7250-emu on 2026-12-21, through openg7250, for fw-m4's chip-access work.
One commit, d59fc16f, on his/next-burst from 458f9882 (the cleared HIS base, review 224). It
is local in openg7250-emu; I fetched it from there, and openg7250 pushes.

## Range checks
- 458f9882 is an ancestor of d59fc16f. The range has one commit and no merges. Author and
  committer are on8st.
- Two files changed, 15 lines in and none out: his/40-ethernet.md and
  his/90-needs-hardware.md.
- Saved for the record: .work/clean-room/r225/his.diff and msgs.txt.

## The text against the cleared version
Both changes match, word for word, the version I sent emu after its first proposal. That
version took out every factory-firmware sentence and used the datasheet's register names.
- **HIS 40:** the bullet "Multi-register frames" comes right after "Version register
  (F2-Q2)", which ends with the CHIP_CONFIG line.
- **HIS 90:** the row comes right after the F2-Q6 row, at the end of the table.

## Statements against the source
I checked the source myself: CH394DS1 V1.2 (WCH "CH394 手册1"), emu's copy at
re/emu/.private/split7/src/CH394DS1-V1.2-cn.pdf, sha256 49722bca...aa49. That is the edition
HIS 40 cites.

| Statement | Source (page from the footers) | Tag |
|---|---|---|
| A frame is a 16-bit offset, an 8-bit control byte and N data bytes; reads and writes run on, the offset rising by 1 after each byte | §5.2.1, p5 | VERIFIED |
| The control byte holds the block select, R/W and reserved bits only | table 5-1, pp5-6 (reserved [1:0] "默认为 0") | VERIFIED |
| Register read: tSC at least 100 ns from the offset to the first data byte; tSR at least 100 ns between data bytes | table 10-4, p35 (tSC "读寄存器 100", tSR "读寄存器 100", ns) | VERIFIED |
| tRI = 0.3·N − 0.3 us in IPv4 mode, N the number of data bytes, no other register access within it | table 10-4, notes 2 and 3 | VERIFIED |
| Socket offsets 0x14 and 0x17 to 0x1D are reserved | table 6-2, p8 | VERIFIED |
| Sn_INT is at 0x02 and Sn_TX_WR1 at 0x25 | table 6-2 | VERIFIED |
| No register is called clear-on-read, and no read side effect is stated either way | the whole register chapter, read for this; correctly left as not known | not known |

No tag is raised beyond the datasheet lines, and no MUST is added.

## The four checks
- **Traceability:** every fact cites a CH394DS1 section, table and page, and I checked them
  against the document.
- **Tags:** VERIFIED only where the datasheet says so. The side effects are marked not
  known.
- **Indirect leaks:** none. The first proposal's factory-firmware statements (frame lengths,
  which registers it reads or writes, its driver's addresses) are out of the text and the
  commit message. Stock behaviour never passes, and it is no evidence of what the chip does.
- **Safety under 0023 and 0025:**
  - The radio check runs after F1 with the product's own test image, LAN only, no RF, as the
    F2-Q6 row does.
  - The text allows no burst read in the product; it only states what is known and opens the
    check.

## Scans
- **Token scan:** CH394, Sn_INT, Sn_TX_WR1, Sn_STA, Sn_TX_FS, Sn_TX_RD and register. All are
  datasheet names used in HIS 40 already.
- **Commit-message scan:** the same names. No stock item.

## Verdict
CLEARED, no findings. When openg7250 pushes d59fc16f to his/next, it becomes the cleared HIS
base, replacing 458f9882.
