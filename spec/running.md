---
code: [src/eval.rs, src/case.rs, src/subject.rs, src/error.rs]
tests: [tests/report.rs]
---
# Running an eval

Run the thing you're testing, the subject, on a list of cases.

## How it works
A case has an id, an input, an optional expected value and tags. The subject turns an input into an
output or an error. It can be an async closure, an async function or a type of your own.

## Rules
- Each case runs once unless the eval sets a number of trials.
- Runs happen one at a time: all the trials of the first case, then the next case.
- A run whose subject returns an error scores 0 and fails for every scorer. The eval carries on.
- With 0 trials, nothing runs.
- An eval can be spawned on a multithreaded runtime when its cases, subject and scorers allow it.

## Not obvious
- A subject's error isn't returned from the eval, because one timeout shouldn't throw away an hour
  of results. It's kept as the reason for the failure.
- Nothing checks that case ids are unique, and nothing reads tags yet.
