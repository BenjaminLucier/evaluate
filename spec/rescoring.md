---
code: [src/eval.rs]
tests: [tests/rescore.rs]
---
# Scoring again

Score the outputs of an earlier report with other scorers, without paying for the outputs again.

## How it works
Set up the eval as usual and give it a report instead of running it. The scorers judge the report's
outputs, and the result is a new report.

## Rules
- The subject isn't called.
- Every scorer of the eval runs. The report's old scores are dropped.
- Runs keep their output, trial, duration and case version. A run whose subject failed stays an
  error.
- The eval and the report need the same case ids. Otherwise nothing is scored.
- Expected values and tags come from the eval's cases, so they can change.
- The result has the old report's metadata, not the eval's.

## Not obvious
- Metadata such as the model says what made the outputs, and the eval may name a newer model by now.
  What changed in the scoring can be noted on the result.
- This is also the way to finish a report after the judge was down.
- To compare two reports after changing a rubric, score both again. Otherwise the change in scores
  is partly the rubric's.
- Nothing notices when a case keeps its id but its input changes.
