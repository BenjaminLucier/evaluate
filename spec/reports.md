---
code: [src/report.rs]
tests: [tests/report.rs]
---
# Reports

What an eval gives back: results for each scorer, to print or to read from code.

## How it works
Each scorer has its mean score, its pass rate, the number of runs (n) and its failures. A failure
names the case and, when known, the reason. Printing a report shows everything but the reasons.

## Rules
- Scorers are listed in the order they were added.
- n is the number of cases times the number of trials. Runs that failed with an error count.
- The mean uses the scores' values. The pass rate uses their verdicts.
- A case that fails any trial is a failing case, and is listed once.
- If nothing ran, there is no mean and no pass rate.

## Not obvious
There is no overall "passed" result. An eval that ran nothing has no failures either, and shouldn't
look like a success.
