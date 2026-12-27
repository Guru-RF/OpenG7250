# HIS gate review 452: 440's radio-keying clearance of the 0cec9687 set suspended

Verdict: **SUSPENDED.** The radio-keying clearance of the 0cec9687 release images (440) is suspended from now. The suspension stays until the new T-B10-51 fail in today's count is placed and cleared by the gate. Until then **no radio keying with any image**: (g) stands, with no set cleared for keying.

This is the case 440 and HANDOVER named: "If the count shows a keying fault, my clearance (440) is to be re-judged."

## What the count shows
The count on 0cec9687 (emulator b915a855, tb eb91dab3, B1 lane c), as relayed by openg7250 on 2026-12-27, has a new fail, T-B10-51, which was not among 660a2a4e's fails:
- the case: (2) iambic, a dot pressed with DUC0 moved to 7.1 MHz and released 5 ms later, inside A3.9a item 3's wait;
- the expectation: no element, no RF over 300 ms, nothing latched;
- the observation: marks [(20945974, 21005974)], rf on [20943607] (+1 more).

The row (spec 9834c375) says: "the same dot with a DUC0 change that needs another RF-path state, released before the bounded wait of A3.9a item 3 ends, forms no element and no RF, and nothing is latched" (B10.5a, A3.1a).

## Why it suspends the clearance
- **An element and RF after the request was released** is a key the operator no longer asks for, an edge latched against A3.1a. It is a keying fault until shown otherwise, not a stream or count row.
- **RF on at 20943607 comes before the mark at 20945974**, 2.4 ms earlier, so the RF and the element may come from different steps. That too needs placing.
- **It touches the same machinery as recent changes:** the relay wait of item 3 (0153 is in ad40e16e but not in 0cec9687), the key path's relay handling (306f8e5d), and the safety tick's due times (0cec9687).
- **0cec9687's clearance rested on the j5 list.** That list did not include T-B10-51, and the count is the wider evidence ON8ST tied the go to.

## What restores it (or clears another set)
1. **The cause placed** by fw-m4 and emu. Is it the image (an edge latched or kept through the wait, or a relay frame or key started after the release), the emulator, or tb's judging? The evidence is the trial's key.log, rf.log and hw.trace in emu's .private.
2. **If it is the image:** a fix, its own full line, and gate review. Then a new set, and the j5 list on it with T-B10-51 added. 0cec9687 then stays never-key, as 660a2a4e does.
3. **If it is the emulator or tb:** the fix reviewed, and T-B10-51 rerun on 0cec9687 passing, with the same case repeated (at least 100 trials of case (2) with store hooks), 0 elements and 0 RF after a release in the wait.
4. **The ad40e16e set:** T-B10-51 is added to its j5 list (449). Its keying clearance waits on the same placement.
5. **Then** my re-judgement in writing, and ON8ST's go anew. openg7250 holds the go meanwhile, which is right.

## Clean-room
Test results and our own firmware. No stock behaviour.
