---
code: [src/agreement.rs]
tests: [tests/agreement.rs]
---
# Agreement

See how well one scorer agrees with another that is taken to be right, such as a judge with your own
labels.

## How it works
Name two scorers of a report. Each run that both scored is one of four: both pass, both fail, a
false pass or a false fail. From those come the accuracy, precision, recall, specificity, F1 and
Cohen's kappa, and the cases where the two disagree.

## Rules
- A pass is a yes, and a fail is a no.
- Runs that either scorer skipped or returned an error for are left out.
- Every trial counts as a run.
- A measure that would divide by zero has no value.
- There is no result if the report lacks one of the scorers.

## Not obvious
- Accuracy can mislead. If 95% of the answers are good, a judge that passes everything is 95%
  accurate. Its specificity and kappa are 0.
- Labels are just another scorer: a check that passes on the expected value. So this needs no API
  for labelling, and works on saved reports and for any yes-or-no classifier.
- The labels belong to answers, not to questions. Label a saved report and score it again, because
  new answers would need new labels.
- Hide the expected value from a judge that is being tested, or it sees your label.
