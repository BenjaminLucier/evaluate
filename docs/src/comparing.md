# Comparing versions

You changed the prompt. Is it better? Run the same cases on both versions and compare the reports.
A comparison pairs each case with itself, so it can tell a real change from the usual variation
much better than two separate means can.

```rust,ignore
{{#rustdoc_include ../../examples/compare.rs:compare}}
```

```text
metadata prompt: v1 -> v2
correct: mean 0.800 -> 0.650 (-0.150, 95% CI -0.275 to -0.025), worse (p = 0.0313, cases: 40, runs: 40 -> 40)
  newly failing: q01, q07, q13, q19, q31, q37
tokens: mean 220.5 -> 170.5 (-22.7%), lower (p = 0.0001, cases: 40, runs: 40 -> 40)
```

The baseline is usually the version in production, saved as JSON from an earlier run; see
[Saving, resuming and scoring again](saving.md). Scorers are matched by name and cases by id.

## Reading a line

Take `correct`:

- **`mean 0.800 -> 0.650`**: the baseline's mean and the new one, over the cases both reports
  scored.
- **`(-0.150, 95% CI -0.275 to -0.025)`**: the **difference** and its confidence interval. The
  interval says how big the change would probably be over many more cases like these. It's entirely
  below 0, so the drop is very likely real, and somewhere between 2.5 and 27.5 points.
- **`worse (p = 0.0313)`**: the **verdict**: better, worse or unclear. A change is better or worse
  when its p-value is below 0.05. The p-value is how often a change at least this large would
  happen by chance if nothing had really changed. Six cases went from pass to fail and none the
  other way: by chance alone, that's as likely as six coin flips all landing the same way, 1 in 32.
- **`cases: 40, runs: 40 -> 40`**: what the comparison rests on.
- **`newly failing:`** lists the cases that passed in every run of the baseline and failed in at
  least one run now: what a regression usually looks like. `also worse:` lists the other cases
  whose score went down, and `better:` those that went up. Each may be chance, a judge's above
  all.

`metadata prompt: v1 -> v2` lists every metadata key that differs, so you can see what changed
between the runs. Some changes make the comparison meaningless: a stricter judge model looks just
like worse outputs. Note the judge's model under its own key, and have the [gate](ci.md) require it
to be the same.

## Unclear isn't unchanged

A verdict of **unclear** means the comparison couldn't tell. The change may be real but too small
for this many cases to show. Even if every score drops from 1 to 0, it takes 6 cases with one trial
to be sure. Look at the difference's interval to see how large a change could be hiding:
[How many cases](sample-size.md) works out how many cases it takes to notice a given change.

The other way round, up to 1 in 20 verdicts is a false alarm when nothing changed. With many
scorers, expect one now and then.

## Verdict and interval can disagree

The verdict and the interval answer different questions. The verdict asks whether the subject
changed **on these cases**. The interval asks how big the change would be **on others like
them**. When a few cases drop hard and the rest don't move, the verdict can be "worse" while the
interval still reaches 0: something certainly broke, but it might be rare. Both are worth reading.

## What's compared

- A case is compared when both reports have at least one score for it. Errors are left out.
- Every compared case weighs the same, however many of its trials were scored.
- A case that the scorer applies to in either report, but that isn't scored in both, is listed as
  `not compared`. An outage in either run shows up here. Cases that were added or removed are
  uncompared by every scorer and metric alike, so the summary lists them once, at the end, as
  `not compared, in every comparison:`.
- A scorer or metric that only one report has is listed with nothing to compare.
- Cases in [groups](cases.md#groups) are counted by group, in the test and the interval.

Errors being left out means a comparison that only looks at the verdict can pass during an
outage: one scored trial is enough to compare a case. A [gate](ci.md) checks errors and uncompared
cases too.

## Metrics

Metrics are compared the same way, but they go **higher** or **lower** instead of better or
worse, since higher is bad for cost and good for, say, recall. The change is shown as a
percentage. Above, the new prompt uses 22.7% fewer tokens, and that's surely not chance.

## After changing a scorer

If you changed a rubric between the two runs, part of the difference is the rubric's. Score the
baseline's saved outputs again with the new rubric before comparing, with `Eval::rescore`; see
[Saving, resuming and scoring again](saving.md).

## Ids must mean the same thing

Cases are matched by id. If a case keeps its id but its input or expected value changes, the
comparison can't tell, and a fixed expected value looks like a better subject. Change the id with
the content, or note a dataset version in the metadata so the comparison lists it.

## From code

```rust,ignore
for scorer in comparison.scorers() {
    if scorer.verdict() == Some(Verdict::Worse) {
        println!("{} got worse by {:?}", scorer.name(), scorer.difference());
    }
}
```

Each `ScorerComparison` has `baseline_mean`, `mean`, `difference`, `difference_interval`,
`p_value`, `verdict`, `cases`, `groups`, `runs`, `errors`, `newly_failing`, `worse_cases`,
`better_cases`,
`uncompared_cases` and `cases_to_detect`. Each `MetricComparison` has the same with a `trend`
instead of a verdict.

[The statistics](statistics.md#comparing-two-reports) explains the tests behind the p-value and
the interval.
