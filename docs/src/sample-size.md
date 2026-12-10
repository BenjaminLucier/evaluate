# How many cases

Too few cases is the most common way evals mislead. Ten cases can't tell a 70% prompt from a 90%
one, and a comparison of twenty rarely notices a real drop. evaluate can tell you how many cases
you need, before you start or from a first run.

## Two questions

There are two different things you might want:

1. **A precise mean.** "Our pass rate is 82%, give or take 5 points." That's a margin of error.
2. **To notice a change.** "If the new prompt is 10 points worse, CI should catch it." That's the
   power to detect a change.

The second usually needs far fewer cases than two precise means would, because a comparison pairs
each case with itself.

## Before any run

Without any results, these give numbers that hold whatever the scores turn out to be:

```rust,ignore
evaluate::cases_for_margin(0.05)  // Some(381): mean within ±0.05
evaluate::cases_for_margin(0.1)   // Some(93):  mean within ±0.1
evaluate::cases_to_detect(0.1)    // Some(401): notice a change of 0.1, 80% of the time
evaluate::cases_to_detect(0.2)    // Some(106): notice a change of 0.2
evaluate::cases_to_detect(0.05)   // Some(1578)
```

They assume the worst: scores split half and half between 0 and 1, and, for a change, that how the
old version did on a case says nothing about the new one. Real evals are rarely that bad, so these
are on the high side.

## From a first run

After running, say, 30 cases, the results know how much your scores really vary:

```rust,ignore
let scorer = &report.scorers()[0];
let needed = scorer.cases_for_margin(0.05);    // total cases for a margin of 0.05
```

And after a first comparison, how much the scores really moved from case to case:

```rust,ignore
{{#rustdoc_include ../../examples/compare.rs:plan}}
```

```text
cases to detect a drop of 0.05: Some(542)
before any run: Some(1578)
```

The two versions in the example mostly agree, case by case, so the comparison needs about a third
of the worst-case number.

Each answer is the **total** number of cases, each with as many trials as the first run.

## Things to know

- **Trust it from 20 or 30 cases.** A first run of only a few cases can make its spread look smaller
  than it is. The same added doubt the intervals use keeps a first run where everything passed, or
  nothing moved, from promising too much.
- **Trials help a little; cases help a lot.** More trials make each case's mean more precise, which
  lowers the answer a little. They can't replace cases: the question is about cases like these.
- **Groups need more.** With [groups](cases.md#groups), the answer is for more groups of the same
  size, and the comparison's is scaled up by the design effect.
- **80% power means 1 in 5 misses.** The numbers are for noticing a change of that size 80% of the
  time, as is usual. In simulation the test reached 77% to 79%, a little short, because it works
  on counts of cases.

Some numbers from simulating a pass rate that fell by 10 points: 20 cases with one trial noticed it
4% of the time, and 50 cases with 10 trials 92% of the time.

The formulas are in [The statistics](statistics.md#how-many-cases).
