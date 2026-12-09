---
code: [src/compare.rs]
tests: [tests/compare.rs]
---
# Comparing with a baseline

Compare a report with an earlier one, and tell a real change from the usual variation.

## How it works
Scorers are matched by name and cases by id. Each scorer gets its mean before and after, a p-value,
a verdict (better, worse or unclear), how many cases and runs that rests on, and the
cases that went up, went down or couldn't be compared.

The p-value comes from a permutation test. If nothing changed, a case's old and new scores are
interchangeable. So the test shuffles them within each case 10,000 times, and counts how often the
mean moves at least as far as it really did.

Metrics are compared the same way, but go higher or lower instead of better or worse.

## Rules
- A case is compared when both reports have at least one score for it. Errors are left out.
- Every compared case weighs the same, however many of its trials were scored.
- A change is better or worse when its p-value is below 0.05. Anything else is unclear.
- The same two reports always give the same p-value.
- A case that the scorer applies to in either report, but that isn't scored in both, is listed as
  not compared.
- Metadata that differs between the reports is listed.
- A metric is compared on the cases that have a value in both reports. Cases with a value in only
  one are listed as not compared.
- A scorer or metric that only one report has is listed, with nothing to compare and no verdict.

## Not obvious
- Higher is bad for a cost and good for a speed, so a metric gets no verdict.
- Unclear doesn't mean unchanged. If every score drops from 1 to 0, it still takes 6 cases with one
  trial, or 1 case with 4 trials, to be sure.
- The test asks whether the subject changed on these cases, not how it would do on others.
- Shuffling stays within a case, so a mix of easy and hard cases doesn't drown out a small change.
- Up to 1 in 20 verdicts is a false alarm when nothing changed. There is no correction for having
  many scorers.
- Nothing notices when a case keeps its id but its input changes. Noting a dataset version in the
  metadata makes that visible.
- A check that only looks for "worse" can pass during an outage, since errors are left out and one
  scored trial is enough to compare a case. It should look at the errors and the cases that weren't
  compared too.
