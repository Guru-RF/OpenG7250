# HIS gate review 330: spec/draft 258129ae..ad8f2879

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the spec). It brings
release notes section 6 and checklist sections 3 to 5 up to fw/v2-m1 09eb8f02.

## Range checks
- 258129ae, the cleared spec head, is an ancestor of ad8f2879. origin/spec/draft is ad8f2879.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 9 lines in and 9 out.
- Saved for the record: .work/clean-room/r330/diff.txt and msgs.txt.

## Clean-room scan
The scan hits only the new cut list: CH394 and the firmware's own terms. There are no hits for
"stock", "V1.0.1", "V2.0.1" or "factory".

## Content
- **The six cuts.** Each is described as the gate reviewed it, with "the same results by fw's
  commits":
  - T2, 3d09f985 (review 315);
  - T3, fae41eae (316);
  - T4, dceebf43 (317);
  - S3, 838355c4 (318);
  - S5, 6605ef21 (320): "never older than the 10 ms read period plus one tick as B9.4 has it",
    which matches 320 and 329's premise line;
  - T6, 09eb8f02 (329).
- **The 4.7 % figure.** It is now labelled as fw-m4's static estimate for the cuts up to
  9028cc17, as relayed then. The margin with the later cuts is still to be measured on the next
  count, and (b) goes to ON8ST below 10 %. That is honest about the estimate's date.
- **The 6185106c reruns so far.** They are stated "as fw's and the bench's terms allow":
  - T-B6-09 passes on dd, and armed on kd waits on its rerun at tb a3ab9df5 (review 328);
  - T-A1-30 passes;
  - T-A3-79 passes with trigger A at tb 6ca86893 (review 326; 327's later change affects only
    the not-applicable path, so not this pass);
  - T-B10-51's break-in case is still an image finding, with fw-m4.

  "No other row of it is claimed." These are rows named as relayed, with no figures.
- **The checklist.** Section 5's fw/v2-m1 head is 09eb8f02, and the T-A3-76 line is unchanged.

## Verdict
CLEARED, no findings. The cleared spec head becomes ad8f2879.
