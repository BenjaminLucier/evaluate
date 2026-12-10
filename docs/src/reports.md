# Reports

A report holds every run, and for each scorer the numbers that sum them up. This page explains
each number, using a support bot asked five questions four times each:

```rust,ignore
{{#rustdoc_include ../../examples/reports.rs:cases}}
```

The bot gets the refund method right only every other time. Each answer's cost is a metric:

```rust,ignore
{{#rustdoc_include ../../examples/reports.rs:eval}}
```

```text
contains: mean 0.900 (95% CI 0.601-1.000), passed 18/20 (90.0%)
  failing: refund-method
  flaky: refund-method
  over 4 trials: all pass 80.0%, at least one passes 100.0%
  by tag: refunds 0.750, shipping 1.000
cost: total 0.00264, mean 0.000132, from 0.000112 to 0.000144 (20 runs)
```

## The mean

`mean 0.900` is the average score. Each case first averages its own trials, then the mean averages
the cases. Here `refund-method` passed 2 of 4 trials, a case mean of 0.5, and the other four cases
1 each: (0.5 + 1 + 1 + 1 + 1) / 5 = 0.9.

Averaging per case first means every case weighs the same. If a hard case lost two trials to
timeouts, averaging all runs together would weigh it less and flatter the result.

## The pass rate

`passed 18/20 (90.0%)` counts runs. It uses the scorers' verdicts where the mean uses their
values, so for a graded scorer such as `Similarity` the two say different things. Every scored run
weighs the same here, so that "passed 18/20" is literally true. When some cases lost trials to
errors, the pass rate and the mean can differ for that reason too.

## The interval

`95% CI 0.601-1.000` is a 95% **confidence interval** for the mean. It answers: if you ran many
more cases like these, where would the mean probably land? Five cases can't say much, so it's
wide. The true rate could plausibly be as low as 60%.

Three things to know:

- **Cases narrow it, trials barely do.** The interval is about other cases, and trials of one case
  say little about the next. To halve the width, take about four times the cases.
  [How many cases](sample-size.md) works out how many for the width you want.
- **It never claims certainty.** With three cases that all pass, the textbook interval is 1.000
  to 1.000. This one adds a little doubt, so three passes give 0.380 to 1.000. In simulations it
  held the true value at least 93% of the time in every setting tried, where the textbook one fell
  as low as 22%.
- **Don't compare two reports by their intervals.** Two intervals can overlap while a comparison
  on the same cases finds a real change, because it pairs each case with itself. Use
  [Comparing versions](comparing.md) for that.

[The statistics](statistics.md#the-interval-for-a-mean) gives the formulas. The plain standard
error, as other tools report it, is `standard_error()`.

## Errors and skipped runs

A summary line can end with `, 1 error` or `, 2 skipped`. **Errors** are runs where the subject or
this scorer failed. **Skipped** runs are of cases this scorer doesn't apply to. Both are left out of
the mean, the pass rate and the interval, and counted on their own. Under the line, `errors:` lists
the cases with errors, just as `failing:` lists the cases that failed at least one trial. A case can
be in both.

If nothing was scored, there's no mean, interval or pass rate. A report never says "everything
passed" about an eval that ran nothing.

## Reliability

With several trials, the report shows how consistent the subject is.

- **`flaky`** lists cases that passed some trials and failed others. They're often the most
  useful cases to read: the prompt works, but not always.
- **`all pass`** (pass^k) is how likely k tries at a case are to *all* pass, averaged over cases.
  `refund-method` passed 2 of its 4 trials, so no 4 of them all passed: 0. The other four cases
  always pass: 1 each. The mean over the five cases is 80%.
- **`at least one passes`** (pass@k) is how likely k tries are to pass *at least once*.

These are worked out for each case from every way to choose k of its scored trials, as in the
HumanEval and tau-bench papers. Use pass^k when every attempt matters, such as an agent acting for
a customer, and pass@k when a user can retry or a later step picks the best of several. A high
mean can hide an unreliable subject: one that passes 90% of the time gets through 8 tries in a row
only 43% of the time.

## Tags

`by tag` gives the mean for each tag. `tagged` narrows a report to the cases with one tag, with
every number worked out again:

```rust,ignore
{{#rustdoc_include ../../examples/reports.rs:tagged}}
```

```text
contains: mean 0.750 (95% CI 0.000-1.000), passed 6/8 (75.0%)
  failing: refund-method
  flaky: refund-method
  over 4 trials: all pass 50.0%, at least one passes 100.0%
  by tag: refunds 0.750
cost: total 0.000968, mean 0.000121, from 0.000112 to 0.000144 (8 runs)
```

Two cases give an interval from 0 to 1: a tag with few cases says almost nothing on its own.

## Groups

Cases that tend to pass or fail together can share a [group](cases.md#groups). Here the refund
questions come from one policy page and the shipping questions from another:

```rust,ignore
{{#rustdoc_include ../../examples/reports.rs:groups}}
```

```text
contains: mean 0.900 (95% CI 0.000-1.000), passed 18/20 (90.0%), 5 cases in 2 groups (design effect 1.44)
  failing: refund-method
  flaky: refund-method
  over 4 trials: all pass 80.0%, at least one passes 100.0%
  by tag: refunds 0.750, shipping 1.000
```

The mean is the same, but the interval now counts **groups**, not cases, and two groups are very
little evidence. The **design effect**, 1.44, says how much the groups inflate the variance of the
mean compared with unrelated cases. Divide the cases by it for how many unrelated cases the eval
is worth: 5 / 1.44 is about 3.5.

Grouping matters. In simulations where cases in a group tended to agree, an interval that ignored
the groups held the true mean as little as 64% of the time, instead of 95%. A case without a group
is a group of its own, so groups of one change nothing.

## Metrics

A metric line gives the total, the mean, the lowest and highest value, and how many runs had one.
Runs whose subject failed have no value, and neither do runs where the closure returned `None`,
NaN or infinity. A failed run's cost isn't counted, because there was no output to read it from.

## Reading it from code

Everything printed is also available from code, for your own dashboards and checks:

```rust,ignore
{{#rustdoc_include ../../examples/reports.rs:code}}
```

```text
mean 0.900
interval (0.601, 1.000)
pass rate 0.900
all 4 trials pass 0.800
flaky ["refund-method"]
```

- `report.scorers()` gives each scorer's `ScorerReport`: `mean`, `interval`, `standard_error`,
  `pass_rate`, `n`, `cases`, `skipped`, `failures`, `errors`, `failing_cases`, `flaky_cases`,
  `all_pass(k)`, `any_pass(k)`, `groups` and `design_effect`.
- `report.metrics()` gives each metric's `total`, `mean`, `min` and `max`.
- `report.runs()` gives every run: its case id, trial, duration, output or error, and each
  scorer's outcome, which is a score, an error or skipped.
- `report.metadata()` gives what the eval noted, such as the model.

## Printing

`{report}` gives the summary above. `{report:#}` adds every failed run with its reason and every
error with its message, which is what you read when something went wrong.
