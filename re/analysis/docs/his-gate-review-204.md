# HIS gate review 204: fw/v2-m4 f7a89436..8a567a35 (FPGA bus: read-back and DSB before every wait)

Requested by openg7250, 2026-12-21. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

f7a89436 is an ancestor of 8a567a35. There is one commit, no merges, and author and committer are
on8st. It changes two files, fpga.rs and forbidden.rs.

The commit adds two helpers in fpga.rs:
- `settle_bsrr`: an ODR read, then `dsb`;
- `settle_moder`: a MODER read, then `dsb`.

One of them now sits between each store that starts a timed phase and that phase's wait. There
are six sites:

| Function | Store | Helper | Wait |
|---|---|---|---|
| drive | data store | settle_bsrr | turnaround |
| drive | MODER to outputs | settle_moder | set-up |
| release | MODER to inputs | settle_moder | turnaround |
| pulse | STB high, after CMD where it is set | settle_bsrr | strobe |
| read | STB high | settle_bsrr | strobe |
| read | STB low | settle_bsrr | set-up |

What does not change:
- the permit counts, the wait loop and the +1;
- the order of the bus accesses.

Each phase at the pin can only get longer. HIS 80's "Bus cycle" order, inputs before the FPGA
drives and outputs only after STB is low, holds as before.

This is the second option of my view on the DSB item. Neither read has a side effect. A
same-peripheral load is ordered behind the earlier store to it. A DSB completes only when every
earlier explicit access has completed, the load included. So the wait starts after the load has
returned, which means after the store has been done at GPIOE.

### Disassembly

I read fw-m4's listing of the emu-ddc0 build, .work/dis/7a11753b-ddc0-bus.txt. The id 7a11753b
does not exist on origin; it is the local build of this change before its final id. The source
lines that the listing shows are the ones in 8a567a35.

Bus::read loop, with the base 0x58021010 (GPIOE's IDR); +4 is ODR and +8 is BSRR:

```
str BSRR ; ldr ODR ; dsb sy ; subs/bne
ldr IDR ; str BSRR ; ldr ODR ; strb ; dsb sy ; subs/bne
```

- The ODR value is discarded, but its load is before the `dsb`, so the `dsb` waits for it.
- drive and command show the same pattern, each with one `dsb sy` per settle.
- The register offsets are the chip's public GPIO layout. Port E and the STB, CMD and D0-D7
  functions are already cleared in HIS 80.

### Guard

forbidden.rs `every_fpga_bus_wait_follows_its_store_a_gpioe_read_back_and_a_dsb` pins:
- both settle bodies;
- each of the five phase texts, as store, settle, wait with nothing between;
- all six `wait(` calls, each right after a settle;
- four settle_bsrr calls and two settle_moder calls;
- five GPIOE accesses a byte in Bus::read.

The P2 groundwork's count of three accesses a byte is superseded, and the commit says so.

## Hardware content

Nothing new:
- the write path through the AXI-to-AHB4 bridge and the ordering argument come from the ARM
  architecture and the chip's reference manual;
- the permit wait values are untouched;
- no stock sequence, value or timing appears.

The release build has no bus path (CLEARED None). The release slot A changes by -16 bytes, the
embedded revision only.

## Scans

- Token scan: GPIOE, ODR, MODER, BSRR, IDR and DSB, in the code and its pins. These are cleared
  HIS 80 names and public register names.
- Commit-message scan: BSRR, GPIO and HIS 80. The same names.

## Test log

fw-m4's rgate-test-8a567a35.log:
- "test result: ok" x294, FAILED x0;
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0", ==COMMIT== 8a567a35.

## Observation

O1: the next emulator image set should carry an objdump listing taken from its own ELF, so the
listing's id matches the cleared commit.

## Verdict

CLEARED, no findings. The cleared fw head is 8a567a35. P2-1, waits as fixed instruction
sequences, still needs the conditions of my view (a lower bound in cycles, not NOPs) and will be
reviewed on its own.
