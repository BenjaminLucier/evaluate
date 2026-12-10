---
code: [src/agreement.rs, src/stats.rs]
tests: [tests/agreement.rs]
---
# Agreement

See how well one scorer agrees with another that is taken to be right, such as a judge with your own
labels.

## How it works
Name two scorers of a report. Each run that both scored is one of four: both pass, both fail, a
false pass or a false fail. From those come the accuracy, precision, recall, specificity, F1,
Cohen's kappa, Scott's pi and Youden's J, and the cases where the two disagree. Recall and
specificity come with 95% intervals.

With those, a pass rate that the scorer gave other runs can be corrected for its mistakes: the
share of those runs that are really good, with an interval that carries the doubt from both sets of
runs.

## Rules
- A pass is a yes, and a fail is a no.
- Runs that either scorer skipped or returned an error for are left out.
- Every trial counts as a run.
- A measure that would divide by zero has no value.
- There is no result if the report lacks one of the scorers.
- The intervals on recall and specificity are Wilson score intervals.
- Scott's pi is kappa with luck worked out from the two pass rates pooled.
- Youden's J is recall plus specificity, less 1. Printing shows it, and says when it is below 0.2.
- The corrected pass rate is the Rogan–Gladen estimate, (pass rate + specificity - 1) / J, kept
  within 0 and 1. There is none without good and bad runs, without other runs, or when J is below
  0.2.
- Its interval uses the variance of Lee et al. (2025): the other runs' pass rate, the specificity
  and the recall each add their own, over J squared. One pass and one fail are added to each count
  first.

## Not obvious
- Accuracy can mislead. If 95% of the answers are good, a judge that passes everything is 95%
  accurate. Its specificity and kappa are 0.
- Labels are just another scorer: a check that passes on the expected value. So this needs no API
  for labelling, and works on saved reports and for any yes-or-no classifier.
- The labels belong to answers, not to questions. Label a saved report and score it again, because
  new answers would need new labels.
- Hide the expected value from a judge that is being tested, or it sees your label.
- A judge that passes bad answers makes a pass rate look better than it is. The correction takes
  that back out, but only works if the labelled runs are like the others, such as a random sample.
- When J is small the correction divides by almost nothing, and a small error in the specificity
  moves the result a lot (Fiedler, 2026). Comparing two subjects with one judge's correction can
  even reverse which is better, so look at J before trusting either.
- When nearly every answer is good, kappa can look fine for a judge that misses most bad answers.
  Scott's pi is lower there, as Thakur et al. recommend.
- In simulation, the corrected interval held the true share 96% to 100% of the time
  (`research_notes/Prior art spike/corrected-coverage.py`). It is cautious, mostly from the labels.
