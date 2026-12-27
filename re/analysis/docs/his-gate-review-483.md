# HIS gate review 483: fw/v2-m4 d975f532..73a8d45a (the console fix)

Verdict: **CLEARED**, no findings, one note (N1, for spec's A3.10 draft and fw-m4).
Cleared fw/v2-m4 head: 73a8d45a.

## Range
- d975f532 (cleared in 472) is an ancestor of origin/fw/v2-m4 73a8d45a. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+75 -9): board/common/src/console.rs, crates/safety/src/console_ring.rs (new) and lib.rs, and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r483/.

## Full line
Its own log shows 325 ok with none failing, 12 CLIPPY-OK, FULL-LINE-OK, no FAILED, `==COMMIT== 73a8d45a`, and DONE code 0.

Flash A is 225036 and B 225068. A product change, so 439's no-change rule does not apply.

## Scans
- Diff token scan: no hits.
- Message scan: TIM1, TIM6, EXTI, SPI1, SPI2, SPI6, Ch394. These are MCU peripherals the firmware uses and cleared HIS names (HIS 40, HIS 85). No stock behaviour.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## The fix
- `console::pump` now takes one byte per critical section. Inside `interrupt::free` it only reads TXE and moves the ring's head and length (`console_ring::take_one`). The TDR write comes after the mask.
- So each masked section is a few instructions, with no loop and no wait for the UART inside.
- A host test covers `take_one`, and a build check sits beside 19d23008's.

## Evidence (emu, read as relayed)
- emu's pc-hooks diagnostic on 08e38ede-kd, T-B10-55 alone, not counted: 235 pump calls.
  - The two longest masked spans were 276 and 274 µs, starting exactly at the "net: load" prints. Every other span was 5 µs or less.
- That matches the counted run's 271.6 and 273.2 µs late services (13 edges, the core at pump + 0x38 and + 0x4c). drdy_shed_ps was 0.
- The cause is placed, and the fix removes it.

## fw-m4's three PRIMASK answers, checked
1. **The longest masked section left** is flash.rs: an erase or program, up to 1.328 s, only after the arm is dropped and RF is gone (B2.3, 0055 point 3). A3.6b already excepts flash work from the 5 ms check ("a sector erase or program cannot be split ... Flash work never overlaps an arm"), and B2.3 counts its time.
   - Outside flash work, the time driver's queue walk masks 5 to 10 µs (emu 3 to 6). No SPI transfer is masked.
   - Consistent with the spec.
2. **No safety reaction relies on a shorter latency.**
   - The safety tick (Table A3-2's reactions, the keyed timeout) runs in thread mode.
   - 0075's 20 µs counts from the fault entry, and HardFault is not masked.
   - The TIM6 backstop trips at 19 to 20 ms.
   - The tightest consumer is the DRDY grid (20.8 µs at 192 ksps).
   - With 10 µs at most masked, all hold.
3. **The pump's masked loop dates from 3edba670 (21 Nov),** so every set since carries it. 19d23008 (my 394) cut a different section (write_bytes' copy).
   - So 0cec9687, ad40e16e and 08e38ede all carry the 276 µs span. It is RX timing, and none of them keys.
   - **The next keying candidate must include 73a8d45a.** fw-m4 says a set and a counted run follow.

## Note
- **N1. A thread-mode stall inside a masked section disables the interrupt-driven backstop.**
  - A3.6's backstop (TIM6) and T-A3-82's stall fixture assume "interrupts and timers run on".
  - If thread mode hangs *inside* `interrupt::free` (a corrupted queue in the time driver's walk, say), PRIMASK stays set. TIM6 never fires, and only the independent watchdog's reset ends a key.
  - With 73a8d45a, the masked sections are short and hold no waits, so the remaining risk is a fault loop inside one.
  - For **spec's A3.10 masked-section MUST (9c830ee0, with ON8ST)**:
    - say that a masked section holds no unbounded loop and no wait on a peripheral;
    - give the longest masked section outside flash work a bound well under the backstop's margin;
    - and name the watchdog's period as the bound for a hang inside one.
  - For **fw-m4**: state the independent watchdog's period against the keyed bound, so the spec can name it.
  - Not blocking for this commit.

## Clean-room
Our own firmware. No stock behaviour.
