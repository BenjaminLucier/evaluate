---
code: [src/pairwise.rs, src/judge.rs]
tests: [tests/pairwise.rs]
---
# Side-by-side judging

Have a model say which of two answers to the same input is better, such as the new version's and
the current one's.

## How it works
A pairwise scorer has a name, one criterion and a judge, like a rubric. The other answer is the
case's expected value: run the version to beat first and put its outputs in the cases.

The judge sees the input, both answers and the criterion twice: once with the output as answer A,
and once with it as answer B. Each reply ends with A, B or TIE. The output wins if the judge picks
it both times, loses if the judge picks the other answer both times, and ties otherwise.

## Rules
- A win is worth 1 and passes. A tie is worth 0.5 and passes. A loss is worth 0 and fails.
- So the mean is the win rate, with a tie as half a win, and the pass rate is how often the output
  was at least as good.
- Cases without an expected value are skipped.
- The output is shown first in the first prompt and second in the second.
- The reason gives the judge's explanation from both orders. When the judge picked whichever answer
  came first, or whichever came second, the reason says so.
- The last line of a reply is the verdict: A, B or TIE, also written as "Answer A" or "Answer B".
  Case and punctuation around it don't matter.
- A judge that returns an error in either order, or whose reply doesn't end with a verdict, is an
  error and not a loss.

## Not obvious
- Judges tend to prefer the answer they see first. Asking in both orders turns that bias into a
  tie instead of a win for whichever version happened to come first.
- A judge also tends to prefer longer answers, and the prompt tells it not to. It may still.
- Comparing two answers is often easier for a model than grading one, and needs no reference
  answer. It only says which is better, not whether either is good enough: keep a rubric for that.
- Each run asks the judge twice, so it costs twice what a rubric does.
- The answer to beat is fixed when it is put in the cases, so every trial and every version is
  measured against the same one.
