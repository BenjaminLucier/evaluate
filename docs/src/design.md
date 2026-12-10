# Design decisions

Every library makes choices that could have gone the other way. These are evaluate's, with the
reasons. If one doesn't fit your use, the reason tells you whether it's likely to change.

## A library, not a platform

evaluate doesn't call models, run a server, keep a database or show a dashboard. You write the call
to your model, so any provider, local model or agent framework works, and the crate needs no keys
and makes no network requests. Results are values in your program: print them, check them in a
test, or save them as JSON for something else to show.

The cost is that you write a few lines of glue a platform would write for you. The gain is that
evals live next to the code they test and run wherever `cargo` does.

## No async runtime

The crate needs `async` because models are slow, but it never spawns a task or sets a timer. Every
run of an eval shares the one task that awaits it. So it works on tokio, async-std, smol, or a
hand-written executor, and the subject can borrow from the code around it without `Send` or
`'static` bounds.

That's also why timeouts and retries are the subject's job: they need a timer, and only the subject
knows what's worth retrying.

## Your types, checked by the compiler

Inputs, outputs and expected values are generic. A scorer states what it needs, and a mismatch is
a compile error, not a runtime surprise halfway through an expensive eval. Agents return structs,
and `on` points a scorer at one part.

The cost is some type annotations, such as `Case::<&str>::new` for a case without an expected
value, and scorers fixed at compile time. To choose a scorer at run time, write an enum that
implements `Scorer`.

## Errors aren't failures

A timeout says nothing about whether an answer would have been good. So a subject's error isn't a
fail: it's left out of the mean and counted apart. An outage doesn't make a prompt look worse, and
one timeout doesn't throw away an hour of results.

The cost is that errors have to be looked at separately, which is why a `Gate` fails on them by
default.

## The scorer decides what passes

A score has a value and a verdict, and the scorer sets both. There's no threshold applied to a
report afterwards, as some libraries offer, because that lets the bar move after the results are
in. A new bar is a new scorer, and `rescore` applies it to saved outputs for free.

## A missing expected value fails

A scorer that needs an expected value fails a case without one, rather than skipping it. A gap in
the data should be visible. Skipping has to be asked for, with `when`.

## No 1 to 10 scale for judges

A `Rubric` asks for pass or fail on one criterion, after a short explanation. Models use number
scales unevenly, someone still has to choose which number passes, and a 7 out of 10 means little on
its own. Several rubrics with one criterion each say more, and each gets its own line in the
report.

## One score per scorer

A judge that rates several criteria in one call would save money. But a scorer returns one score,
and changing that would change the `Scorer` trait for every user. Until people ask for it, use one
rubric per criterion, or a check that reads a shared verdict.

## Statistics that err on the side of doubt

Intervals add a little doubt so that a few cases that agree don't look certain; groups count once;
comparisons pair cases and test the change. Each choice was simulated against the alternatives,
and each makes the crate say "not sure yet" more often than a naive version would. An eval that
says "not sure" when it isn't is a nuisance. One that says "fine" when it isn't ships regressions.

## No overall "passed"

A report has no single pass or fail. An eval that ran nothing has no failures either, and shouldn't
look like a success. A `Gate` makes the decision explicitly, against a baseline.

## Strict text by default

`ExactMatch` and `Contains` compare text as it is. Every benchmark cleans text in its own way, so
a silent clean-up would make scores impossible to compare. Clean-up is a function you call from
`normalize`, so it shows in the code.

## Few dependencies

The only required dependency is `thiserror`. JSON support is behind the `json` feature, and
features that would add a dependency for one line of code, such as a regular expression scorer,
are left to checks.
