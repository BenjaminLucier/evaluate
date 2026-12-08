---
code: [src/report.rs]
tests: [tests/report.rs]
---
# Reports

What an eval gives back: every run, and results for each scorer, to print or to read from code.

## How it works
A run is one trial of one case. It keeps the subject's output or error, how long the subject took
and each scorer's score or error.

Each scorer has its mean score, its pass rate, the number of scored runs (n), its failures and its
errors. Both name the case and the trial. A failure has a reason when the scorer gave one. Printing
a report shows the numbers and the ids of the failing cases and the cases with errors.

## Rules
- Runs are listed case by case and trial by trial, whatever order they finished in. Trials count
  from 1.
- Scorers are listed in the order they were added.
- A run is an error for a scorer when the subject or that scorer returned an error.
- Errors are left out of n, the mean, the pass rate and the failures.
- The mean uses the scores' values. The pass rate uses their verdicts.
- A case that fails any trial is a failing case, and is listed once. Cases with errors work the same
  way, and a case can be both.
- If nothing was scored, there is no mean and no pass rate.

## Not obvious
- A timeout says nothing about how good the answers are, so an outage doesn't lower the mean. The
  other side is that one pass and nine timeouts is a 100% pass rate, so a check on the pass rate
  should look at the errors too.
- There is no overall "passed" result. An eval that ran nothing has no failures either, and
  shouldn't look like a success.
- Errors are kept as text, so a report can be cloned and compared.
