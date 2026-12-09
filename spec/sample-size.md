---
code: [src/sample_size.rs, src/report.rs, src/compare.rs]
tests: [tests/sample_size.rs]
---
# How many cases

Work out how many cases an eval needs, for a mean as precise as you want or to notice a change of a
given size.

## How it works
Before any run, two functions give numbers that hold whatever the scores turn out to be: the cases
for an interval no wider than a margin either side of the mean, and the cases for a comparison to
call a change of a given size better or worse about 80% of the time.

After a first run, a scorer's results work out the same from how much its case means really vary.
After a first comparison, a scorer's comparison works it out from how much the scores really moved
from case to case.

## Rules
- Margins and changes are above 0 and at most 1. Anything else, NaN included, has no answer.
- The answer is the total number of cases, at least 1, each with as many trials as the first run.
- From a first run, the spread includes the two perfect scores and two zeros the interval adds.
- From a first comparison, the spread includes a case that went from 0 to 1 and one that went from
  1 to 0.
- A report or comparison with nothing scored or compared has no answer.
- The comparison uses a 95% confidence level and 80% power, like a two-sided test at 0.05.

## Not obvious
- Before any run, the worst case is half the scores 0 and half 1, and for a comparison also that
  the two versions do well or badly on different cases. Real evals are rarely that bad, so the
  numbers are on the high side: 381 cases for a margin of 0.05, and 401 to notice a change of 0.1.
- The two versions usually find the same cases hard, so a comparison needs far fewer cases than two
  separate intervals would suggest.
- A first run of only a few cases can make its spread look smaller than it is. The added scores
  keep a first run where everything passed, or nothing moved, from promising too much. Twenty or
  thirty cases make the answer worth trusting.
- More trials narrow the spread of each case's mean, so they lower the answer a little. They can't
  replace cases: the interval is about other cases like these.
- In simulations, comparisons of the size asked for noticed the change 77% to 79% of the time, and
  more often when most scores were near 0 or 1. The test works on counts of cases, so it falls a
  little short of the 80% the formula aims for.
