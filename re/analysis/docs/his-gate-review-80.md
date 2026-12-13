# HIS gate review 80: tb/v1.1 45951218..eae1cef3

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Range: tb/v1.1 45951218..eae1cef3. It starts at the cleared head (review 72), so there is no
  gap. Origin's tb/v1.1 is at eae1cef3. The diff is in `.work/clean-room/r80/`.

## The commits

- **56c85483.** Imports spec/draft 282ebbfa, which review 73 cleared, and rebuilds the
  catalogue.
- **5596f049 and 94972cd8.** The reference model and the bench follow 282ebbfa.
  - Only the sensors that P-SEN-2 lists are judged. A listed sensor the model does not read is
    missing after its detection time.
  - The class 2 causes of T-A3-05 and -14, and T-A3-02's "sensor missing" row, move to the PA
    temperature. That is the sensor tb's simulated P-SEN-2 lists, with 600 s, as before.

  This is spec logic and simulated values.
- **364b76ef.** On the emulator without `sensor_conv`, `sensor.set` sends raw words from tb's
  simulated set (`sim_raw`).
  - The simulated P-SEN-1 coupler constants change from c1 1.2 and 1.1 to c1 100 and c2 50, so
    W = (x / N × c1)² / c2 reaches 200 W at x = 4095.
  - The constants are named the bench's `POWER_C`, and the reference model's encodings use the
    same ones.
  - These are simulated values, chosen so that every injected value has a word. They are not
    coupler facts; the coupler stays HIS-11's, pending.
  - The supply and PA temperature words are review 72's simulated laws.
- **d9c1cdd6.** T-A2-07 takes the three TX_ARM_STATE copies' gaps from the radio's send times
  in net.log, where the endpoint offers it. This is a bench method.
- **2cf7e520.** `t_rf_off` is taken from the model's endpoint (`model.t_rf_off_ms`), then from
  the params, then 30 ms, the model's simulated P-RF-3. P-RF-3 stays pending.
- **eae1cef3.** The settle variant: T-A3-52 is judged by A3.9a item 3a (`item_3a_outcome`) on a
  model where a relay cannot be commanded again before it has settled. This is spec logic and
  tests.

No hardware value is used, and nothing comes from stock. Every number is tb's simulated set or
a spec rule.

## Verdict

**CLEARED.** There are no findings. Nothing goes beyond his/next 40d38eb1. After the push, the
cleared tb/v1.1 head is eae1cef3, which is already on origin.
