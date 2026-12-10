---
code: [src/eval.rs, src/concurrent.rs, src/case.rs, src/subject.rs, src/error.rs]
tests: [tests/report.rs, tests/concurrency.rs]
---
# Running an eval

Run the thing you're testing, the subject, on a list of cases.

## How it works
A case has an id, an input, an optional expected value, tags and an optional group. The subject
turns an input into an output or an error. It can be an async closure, an async function or a type
of your own.

## Rules
- Each case runs once unless the eval sets a number of trials.
- Runs start in order: all the trials of the first case, then the next case.
- Runs happen one at a time unless the eval sets how many can go at once. 0 counts as 1.
- A run counts towards that limit until its last scorer is done. Its scorers take turns.
- A slow run doesn't stop later ones from starting while there's room under the limit.
- Two cases can't share an id, and two scorers or two metrics can't share a name. The eval returns
  an error before anything runs.
- A run whose subject returns an error isn't scored. It counts as an error for every scorer, and the
  eval carries on.
- A callback can see each run as soon as it has been scored, in the order they finish.
- With 0 trials, nothing runs.
- An eval can be spawned on a multithreaded runtime when its cases, subject and scorers allow it.

## Not obvious
- Timeouts and retries are the subject's job: they need a timer, and only the subject knows what is
  worth trying again. The recipes in the docs show how.
- A panic in a subject ends the eval.
- A subject's error isn't returned from the eval, because one timeout shouldn't throw away an hour
  of results. It's kept in the report.
- One at a time is the default because providers limit how fast they can be called.
- All runs share one task, so the crate needs no runtime and the subject doesn't have to be
  thread-safe. Waiting overlaps, computing doesn't.
- Tags don't change what runs. They split up the report, and can choose which cases a scorer applies
  to.
