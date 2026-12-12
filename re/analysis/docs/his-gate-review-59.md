# HIS gate review 59: HIS 90 row F2-Q1 split (emu 447ddb9e on his/next-spi90)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250-emu.
- Base: his/next 7ca84726. Change: 447ddb9e, whose parent is 7ca84726. It is one line in
  `his/90-needs-hardware.md`, and it is local in emu's his-next worktree.
- Author and committer: ON8ST, 258096273+on8st@users.noreply.github.com.
- Origin: review 58, remark R2.

## Check

| Column | Change | Basis | Ruling |
|---|---|---|---|
| What is known now | "the maximum SPI clock is closed (62 MHz, CH394DS1)" becomes "the chip's maximum SPI clock is closed (62 MHz, CH394DS1); the board link's is open: about 17 MHz seen in use (MEDIUM, `40-ethernet.md`)" | HIS 40's "SCK" bullet: 62 MHz is the chip's limit only (VERIFIED, datasheet); the board link is not measured; about 17 MHz seen in use (MEDIUM) | passes |
| What is needed | Adds "for an SCK above about 17 MHz, a check of the board link on the radio" | Follows from HIS 40's "until the link is measured". It is a digital-link check with no RF and no keying, so it does not touch decisions 0023 and 0025 | passes |

The change adds no new value, tag or source. The row now agrees with HIS 40: before it,
the row called the SPI clock closed while HIS 40 kept the board link open. No other line
of the file changes.

Nit N1, no change needed: the row's title is still "CH394 minimum RST# low time", although
the row now also carries the SPI clock. A later edit could add ", maximum SPI clock".

## Verdict

**CLEARED.** 447ddb9e may go to his/next.
