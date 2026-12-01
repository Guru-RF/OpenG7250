# g7250ctl capture into the radio harness: T-A3-27

`map.txt` and `t0.csv` to `t2.csv` are synthetic scope captures written by the testbench (the decode rows are
synthetic, not P-RF-1): 10 µs a sample from -0.5 ms to 40 ms, columns TIME, PF4 (high in RX), A7 (SEND), B0 and B1
(the relay bits), LATCH (PA11).

`r.json` is the readings file openg7250-ctl made from them on 2 Dec 2026 with ctl 8cd8438 (`g7250ctl 0.1.0 (commit
8cd8438b5c12)`, "capture writes a bus event only when its value changes"):

    g7250ctl capture --map map.txt --test T-A3-27 --scope 0=t0.csv --scope 1=t1.csv --scope 2=t2.csv --out r.json

ctl gave the file's SHA-256 as 959ceb35…; the text here is as ctl sent it in its message. `unit/test_capture_ctl.py`
reads it. The bench never builds or runs g7250ctl, which builds from the firmware's protocol crate.
