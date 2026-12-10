---
code: [src/report.rs, src/metric.rs, src/stats.rs]
tests: [tests/report.rs, tests/metrics.rs]
---
# Reports

What an eval gives back: every run, and results for each scorer, to print or to read from code.

## How it works
A run is one trial of one case. It keeps the subject's output or error, how long the subject took
and what each scorer made of it: a score, an error or skipped.

Each scorer has its mean score, its pass rate, the number of scored runs (n), the number of skipped
runs, its failures and its errors. Failures and errors name the case and the trial. A failure has a
reason when the scorer gave one. Printing a report shows the numbers and the ids of the failing
cases and the cases with errors.

A mean comes with a 95% confidence interval: where it would be with many more cases like these,
and its plain standard error. A report can be narrowed down to the cases with one tag, and printing
it shows each tag's mean.

With several trials, a scorer also has its flaky cases, and how likely k trials of a case are to all
pass (pass^k) or to pass at least once (pass@k).

A metric is a number of your own for each run, such as its cost. The report has the total, the mean,
the lowest and the highest.

## Rules
- Runs are listed case by case and trial by trial, whatever order they finished in. Trials count
  from 1.
- Scorers are listed in the order they were added.
- A run is an error for a scorer when the subject or that scorer returned an error.
- Errors and skipped runs are left out of n, the mean, the pass rate and the failures.
- The mean uses the scores' values. It is the mean of each case's own mean, so every case with a
  score weighs the same.
- The pass rate uses the scores' verdicts. Every scored run weighs the same.
- An eval can note metadata, such as the model or the prompt's version, and the report keeps it.
- A case that fails any trial is a failing case, and is listed once. Cases with errors work the same
  way, and a case can be both.
- A flaky case passed some of its scored trials and failed others.
- pass^k and pass@k are worked out for each case from every way to pick k of its scored trials, and
  averaged over the cases. Cases with fewer than k scored trials are left out.
- If there are flaky cases, printing shows both for the number of trials that every case has.
- The detailed printout (`{:#}`) lists every failed run with its reason and every error.
- The interval uses one mean per case and never goes outside 0 to 1.
- When every case's mean is 0 or 1, it is the "plus four" interval: two perfect scores and two
  zeros are added.
- Otherwise it is a Student's t interval on the case means. Their variance has one more case's worth
  of the widest spread the mean allows (mean times one minus the mean) mixed in.
- The standard error is the sample spread of the case means over the square root of their number,
  with nothing added. It needs two cases.
- Metrics leave out runs without a value: the closure returned none, NaN or infinity, or the subject
  failed. Two metrics can't share a name.
- If nothing was scored, there is no mean, no interval and no pass rate.

## Not obvious
- A timeout says nothing about how good the answers are, so an outage doesn't lower the mean. The
  other side is that one pass and nine timeouts is a 100% pass rate, so a check on the pass rate
  should look at the errors too.
- When a hard case loses trials to timeouts, weighing every run the same would lift the mean. The
  pass rate stays a plain count, so that "passed 3/4" is true. The two can differ for that reason.
- The textbook interval has no width when every case passes. In simulations with 5 cases and a true
  pass rate of 95%, it held the true value 22% of the time. With the four added scores it was 97%,
  and at least 93% in every other setting tried. With few cases it is often wider than it has to be.
- For graded scores the four added scores are far from the rest, and made the interval 1.6 to 2.2
  times as wide as needed when the scores varied little. A plain t interval went the other way: on
  skewed scores with 5 to 10 cases it held the true mean only 90% to 92% of the time, and it has no
  width when every case agrees. With the added spread it held the true mean at least 94% of the time
  in every setting simulated, from 3 to 50 cases (`research_notes/Prior art spike/`).
- The interval is about other cases, the comparison with a baseline about the same ones. So two
  intervals can overlap when the comparison finds a real change.
- Trials of a case aren't separate evidence about other cases, so the interval counts cases.
- What a failed run cost isn't counted, because the subject returned no output to read it from.
- A high mean can hide an unreliable subject. One that passes 90% of the time gets through 8 trials
  in a row only 43% of the time.
- There is no overall "passed" result. An eval that ran nothing has no failures either, and
  shouldn't look like a success.
- Errors are kept as text, so a report can be cloned and compared.
