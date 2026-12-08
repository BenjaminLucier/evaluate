---
code: [src/score.rs, src/scorer.rs, src/scorers.rs]
tests: [tests/scorers.rs]
---
# Scoring

Each scorer judges every output on its own.

## How it works
A score is a value from 0 to 1, a pass or a fail, and an optional reason. The scorer decides what
passes, so 0.7 can pass one scorer and fail another. A scorer sees the whole case and the output.

## Rules
- A score that is NaN or outside 0 to 1 can't be made.
- `ExactMatch` passes when the output equals the expected value.
- `Contains` passes when the output contains the expected text. Upper and lower case differ.
- Both fail a case that has no expected value.
- A scorer that can't reach a verdict returns an error. Other scorers still judge the output.

## Not obvious
- An out-of-range value is an error, not clamped. A judge that answers 7 out of 10 would otherwise
  turn into a perfect score.
- A missing expected value fails instead of being skipped, so a gap in the data shows up.
- Scorers are fixed when the code is compiled. Choosing them while it runs would need boxed futures.
