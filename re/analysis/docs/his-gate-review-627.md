# HIS gate review 627: spec/draft 32e03e98..92975321

Range: one commit on spec/draft (on origin), reviewed from the last
cleared spec head 32e03e98 (review 626). Editorial.

Verdict: **CLEARED, no findings.** 626 N1 is closed.

## What changed

- **CHANGELOG:** "(draft, held" is dropped from the three older entries:
  - A3.9a items 2 and 4;
  - A3.5 "Entry" with code 19;
  - A3.10 (DL1) with code 19.

  spec checked that all three were on origin.
- **B10.7 "DUC FIFO while unkeyed"** gains one sentence. P-TIM-2
  declares the FIFO the build holds while keyed. A larger keyed FIFO
  declares its size, and one of 20 packets declares 4800. A larger keyed
  capacity leaves the unkeyed depth unchanged, at most 4800 samples and
  25 ms (0157).
- A CHANGELOG Editorial entry for it.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st. The leak
  scan of the diff and the message is clean, with 0 stock words.
- **The sentence is editorial.** It reads 0157's decision items 1 and 3
  together: keyed capacity at least 4800, and P-TIM-2 a board value built
  into the image. It adds no MUST and moves no bound. 20 packets of 240
  samples is 4800. The unkeyed rule of B10.7 (at most 4800 samples, 25 ms)
  is unchanged.
- No hardware fact and no stock basis. The exact keyed capacity and the
  underrun time stay pending (P-TIM-2; HIS-18), as in Annex P.
- The CHANGELOG entries keep their content; only the held markers go.

Cleared spec head: 92975321.
