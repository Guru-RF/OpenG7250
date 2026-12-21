# HIS gate review 206: fw/v2-m4 33e311f0..4a77bf73 (P2-1 waits counted at build time, P2-2 read unrolled per sample)

Requested by openg7250, 2026-12-21. Range on origin, fetched. Cleared HIS base: his/next 4333c01a.

## Range

33e311f0 is an ancestor of 4a77bf73. There are two commits, 5bfb6e8f and 4a77bf73, no merges,
and author and committer are on8st on both. Three files change: fpga.rs, fpga_gate.rs and
forbidden.rs.

### 5bfb6e8f, P2-1

**The constants come from the build's permit source.** `fpga_gate::BUILD_WAITS` is the waits of
the build's one permit source, the same constants `permit()` takes:
- in the emulator-fpga-bus build, EMULATOR's (1, 1, 1);
- otherwise CLEARED's, which is None today.

With no source, every wait is `u32::MAX`, never a short one; no bus code runs then. A host test in
both feature sets checks that every permit of the build carries exactly `BUILD_WAITS`. This meets
my condition that the constants are the cleared permit values and nothing else.

**The wait itself.** `wait!(W.<phase>)` works like this:
- for K below 64, it emits K + 1 `adds r, r, #1` on one register in an `asm!` block (nomem,
  nostack);
- for K of 64 or more, it calls the old `wait_loop` with its +1.

There is no NOP. Each add reads the result of the one before, so no two can issue together. An
ALU result is ready at the earliest in the next cycle, so the chain takes at least K + 1 cycles.
This is option (a) of my view.

**The wait starts after the DSB.** The DSB holds every later instruction until it completes, and
it waits for the ODR or MODER read-back, so the chain starts only after the store is done at
GPIOE.

The order of the `asm!` chain behind the DSB is not guaranteed by the language. The commit says so
itself. It is pinned in source and must be confirmed by objdump per image set (review 204 O1).

### 4a77bf73, P2-2

`fpga_gate::read_bytes` does the read:
- a sample's six cycles are written out as an array expression, which Rust evaluates left to
  right;
- the bytes left over after the whole samples are read one at a time, because a ring wrap can
  split a sample.

Each cycle is `ReadCycle`: `strobe_on` (BSRR store, settle, strobe wait), then `latch` (the IDR
read), then `strobe_off` (BSRR store, settle, set-up wait). Other details:
- `ReadStrobe` keeps the STB words in registers;
- `bsrr_pin` follows the reference manual's public BSRR layout;
- `settle_bsrr` and `settle_moder` become free functions with the same bodies;
- a const assert ties `SAMPLE_STROBES` (6, HIS 80 F4-Q4, already cleared) to `ddc::SAMPLE_BYTES`.

The host test compares the unrolled read with the byte loop. For every length 0 to 48 and every
split point, it checks that the operation sequence and the bytes are equal and that there are
3n operations.

### Disassembly

I read fw-m4's p22 listing, .work/dis/p22-78cb7d8e-ddc0-read.txt. The id 78cb7d8e is the local id
before 4a77bf73, so review 204 O1 still applies to the image set.

In Bus::read's unrolled sample, every cycle is:

```
str BSRR ; ldr ODR ; movs #0 ; dsb sy ; adds ; adds ; ldr IDR ; str BSRR ; ldr ODR ; movs #0 ; dsb sy ; adds ; adds
```

- Each IDR read sits between the STB-active store and the STB-back store.
- The `movs` that reuses the read-back's register comes before the `dsb`, and the `dsb` still
  waits for the load.
- Bus::read is 0x16a bytes, as the commit message says. "0x16a" was the commit-message scan's
  only hex hit, and it is this size, not a register value.

### Guards

forbidden.rs pins:
- `W`, `chain_len` (K + 1), the `asm!` text, no NOP, `CHAIN_MAX` and the loop's +1;
- the permit sources;
- the three `ReadCycle` bodies;
- Bus::read's body and `read_cycle`'s order;
- the five GPIOE accesses a byte.

The DSB pins follow the free functions with the same strength.

## Hardware content

Nothing new:
- the BSRR layout, the GPIOE register offsets and the M7's issue rules are public;
- STB, the six strobes a sample and the bus-cycle order are already cleared in HIS 80;
- the wait values are the build's permit only, EMULATOR's in the emulator build;
- no stock sequence, value or timing appears.

The release slot A is unchanged at 228772, because the release build has no bus path.

## Scans

- Token scan: GPIOE, BSRR, IDR, ODR and MODER, STB, latch, the `asm!` text, RM0468's BSRR layout
  and HIS 80 F4-Q1 and F4-Q4. All are cleared or public.
- Commit-message scan: 0x16a (the size of Bus::read), BSRR, GPIO, HIS 80, latch and "register".
  None is a withheld item.

## Test logs

fw-m4's rgate-test-5bfb6e8f.log and rgate-test-4a77bf73.log each show:
- "test result: ok" x294, FAILED x0;
- FULL-LINE-OK x2, ten ==RUN== and ten CLIPPY-OK;
- "rgate: ended DONE code 0", and ==COMMIT== at its own id.

## Observations

- O1: review 204 O1 now also covers the chain's place after each DSB. The next emulator image set
  carries an objdump listing from its own ELF, showing for every wait: store, read-back, dsb, then
  the K + 1 dependent adds.
- O2: the cycle bound rests on the architecture: dependent ALU operations at most one a cycle, and
  DSB holding later instructions. When CLEARED is set for a radio build, the first bench check of
  the bus should measure the STB width and the set-up and turnaround times at the pins against the
  permit (F4-Q1), before that build is used for RX.

## Verdict

CLEARED, no findings. The cleared fw head is 4a77bf73. P2-3 and P2-4 stay declined as in my view.
