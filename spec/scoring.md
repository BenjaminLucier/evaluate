---
code: [src/score.rs, src/scorer.rs, src/scorers.rs, src/adapters.rs, src/context.rs]
tests: [tests/scorers.rs, tests/adapters.rs]
---
# Scoring

Each scorer judges every output on its own.

## How it works
A score is a value from 0 to 1, a pass or a fail, and an optional reason. The scorer decides what
passes, so 0.7 can pass one scorer and fail another. A scorer sees the whole case, the output,
how long the subject took and which trial it was.

A check is a scorer made from a closure. Three functions change a scorer you already have: `on` has
it judge one part of the output, `named` gives it another name and `when` limits it to some cases.

## Rules
- A score that is NaN or outside 0 to 1 can't be made.
- `ExactMatch` passes when the output equals the expected value.
- `Contains` passes when the output contains the expected text. Upper and lower case differ.
- Both fail a case that has no expected value.
- A check returns true or false, worth 1 or 0, or a whole score.
- `on` and `when` keep the scorer's name. All three keep skipping the cases it skips.
- A scorer can say which cases it applies to, and `when` does that for an existing scorer. Runs of
  the other cases are skipped, also when the subject returned an error.
- A scorer that can't reach a verdict returns an error. Other scorers still judge the output.

## Not obvious
- An out-of-range value is an error, not clamped. A judge that answers 7 out of 10 would otherwise
  turn into a perfect score.
- A missing expected value fails instead of being skipped, so a gap in the data shows up. Skipping
  has to be asked for.
- A scorer decides whether it applies from the case alone. It can't skip an output it doesn't like.
- There is nothing special for agents. A subject can return the tools it called as part of its
  output, where a check can read them. `on` then lets the other scorers judge just the answer.
- Scorers are fixed when the code is compiled. To choose one while it runs, write an enum that
  implements `Scorer`.
