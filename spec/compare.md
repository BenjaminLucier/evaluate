---
code: [src/compare.rs, src/stats.rs]
tests: [tests/compare.rs]
---
# Comparing with a baseline

Compare a report with an earlier one, and tell a real change from the usual variation.

## How it works
Scorers are matched by name and cases by id. Each scorer gets its mean before and after, the
difference with a 95% confidence interval, a p-value, a verdict (better, worse or unclear), how many
cases and runs that rests on, how many of the report's runs ended in errors, and the cases that
went up, went down or couldn't be compared. A [gate](gate.md) turns this into a pass or fail for CI.

The p-value comes from a permutation test. If nothing changed, a case's old and new scores are
interchangeable. So the test shuffles them within each case 10,000 times, and counts how often the
mean moves at least as far as it really did. When every compared case has one score of 0 or 1 in
each report, shuffling can only swap a case's two scores, and the p-value is worked out exactly with
the sign test.

Metrics are compared the same way, but go higher or lower instead of better or worse.

## Rules
- A case is compared when both reports have at least one score for it. Errors are left out.
- Every compared case weighs the same, however many of its trials were scored.
- A change is better or worse when its p-value is below 0.05. Anything else is unclear.
- The difference is the report's mean less the baseline's, over the compared cases.
- Its interval is a paired t interval on each case's change. The changes' variance has one more
  case's worth of the widest spread the difference allows (one minus its square) mixed in. It never
  goes outside -1 to 1.
- Metrics get no difference interval, since their values have no bounds.
- When any two compared cases share a group, the test flips the sign of each group's total change
  instead of shuffling within cases: every way for up to 16 groups that changed, 10,000 times at
  random above that. The difference interval counts groups as the report's interval does, and the
  number of cases for a change is scaled up by the design effect. The summary gives the number of
  groups.
- A case's group is taken from the report, or from the baseline if the report has none for it.
- The same two reports always give the same p-value.
- A case that the scorer applies to in either report, but that isn't scored in both, is listed as
  not compared.
- A case is newly failing for a scorer when it passed in every scored run of the baseline and
  failed in at least one of the report's. Newly failing cases are usually among the worse ones; the summary
  lists them first and leaves them out of its list of the other worse cases.
- The summary of a whole comparison lists the uncompared cases that most of its scorers and
  metrics share once, at the end, with how many of them share it. A scorer or metric whose list
  differs keeps its own. A scorer or metric with nothing to compare has no list.
- Metadata that differs between the reports is listed.
- A metric is compared on the cases that have a value in both reports. Cases with a value in only
  one are listed as not compared.
- A scorer or metric that only one report has is listed, with nothing to compare and no verdict.

## Not obvious
- Higher is bad for a cost and good for a speed, so a metric gets no verdict.
- Unclear doesn't mean unchanged. If every score drops from 1 to 0, it still takes 6 cases with one
  trial, or 1 case with 4 trials, to be sure.
- The test asks whether the subject changed on these cases, not how it would do on others. The
  difference's interval is about others. So when a few cases drop hard and the rest don't move, the
  verdict can be worse while the interval still reaches 0.
- Without the added spread, the interval held the true change only 83% of the time with 5 cases,
  and had no width when every case moved alike. With it, at least 95% from 5 to 50 cases in
  simulation (`research_notes/Prior art spike/`).
- The sign test gives the value the shuffles aim at, without their noise or their floor of 1 in
  10,001.
- Shuffling stays within a case, so a mix of easy and hard cases doesn't drown out a small change.
- Cases in a group were often made together, like the turns of one conversation, so a change in one
  says little about the next. Counting them apart would call chance a change: six cases in three
  groups that all drop are worse at p = 0.03 apart, but only p = 0.25 as groups.
- Up to 1 in 20 verdicts is a false alarm when nothing changed. There is no correction for having
  many scorers.
- Nothing notices when a case keeps its id but its input changes. Noting a dataset version in the
  metadata makes that visible.
- A check that only looks for "worse" can pass during an outage, since errors are left out and one
  scored trial is enough to compare a case. It should look at the errors and the cases that weren't
  compared too.
