---
code: [src/score.rs, src/scorer.rs, src/scorers.rs, src/adapters.rs, src/context.rs, src/lists.rs,
  src/valid_json.rs]
tests: [tests/scorers.rs, tests/adapters.rs, tests/lists.rs, tests/json.rs]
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
- `Within` passes a number within an absolute tolerance of the expected one, a share of it, or
  either. NaN fails.
- `Overlap` scores a list by the items it shares with the expected list: precision, recall or F1.
  Items are matched one to one and order doesn't matter. Only a perfect score passes unless the
  threshold is lowered.
- `ToolCalls` checks the calls an agent made against the expected calls: exactly, in any order, in
  order with others allowed in between, or including the expected ones with others allowed. The
  reason names the calls that were missing, not expected or out of order.
- `ValidJson` passes output that parses as a given type, or as any JSON. It needs the `json`
  feature.
- All of them fail a case that has no expected value, except `ValidJson`, which doesn't use it.
- `Overlap`, `ToolCalls` and `Retrieval` can also compare two lists directly, for a check whose
  expected value holds the list along with other things.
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
- An agent returns the tools it called as part of its output. `on` lets `ToolCalls` judge just the
  calls and the other scorers just the answer. A call is whatever type you make it, so whether the
  arguments count is up to its `PartialEq`.
- A scorer reads the case's whole expected value, so a case can't hold an expected answer for
  `Contains` and expected calls for `ToolCalls` at once. Then a check calls `compare` with the part
  it needs.
- There is no regular expression scorer, since it would add a dependency for what a check does in
  one line.
- Scorers are fixed when the code is compiled. To choose one while it runs, write an enum that
  implements `Scorer`.
