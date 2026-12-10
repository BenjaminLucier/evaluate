# How the pieces fit

An eval has five parts. Once you know them, every page in this book is about one of them.

```mermaid
flowchart LR
    C[Cases] --> S[Subject]
    S -->|output or error| SC[Scorers]
    C -.->|expected value| SC
    SC -->|scores| R[Report]
    R --> CMP[Comparison]
    B[Baseline report] --> CMP
    CMP --> G[Gate]
```

## The parts

| Part | What it is | In code |
|---|---|---|
| **Case** | One input to test, with an id, an optional expected value, tags and a group | `Case<I, E>` |
| **Subject** | The thing under test: input in, output or error out | any `async fn(&I) -> Result<O, Error>` |
| **Scorer** | Judges one output: a score from 0 to 1, a pass or fail, and maybe a reason | `Scorer<I, O, E>` |
| **Run** | One trial of one case: the output or error, how long it took, and each scorer's verdict | `Run<O>` |
| **Report** | Every run, and each scorer's mean, interval, pass rate, failures and errors | `Report<O>` |

`I`, `O` and `E` are your types: the input, the output and the expected value. A case's input can
be a string, a struct of chat messages, or the path to a file. The output can be a string, or a
struct with an answer, the tools an agent called and the tokens it used. The compiler checks that
every scorer can read them.

Two more parts turn reports into decisions:

| Part | What it is | In code |
|---|---|---|
| **Comparison** | Two reports on the same cases: what got better or worse, and whether it's more than chance | `Comparison` |
| **Gate** | Rules for CI: no drop, no errors, every case compared | `Gate` |

## The words

A few words have exact meanings in this book and in the API.

- **Trial.** Each case can run several times, because a model's answers vary. Each run is one
  trial, numbered from 1.
- **Score.** A value from 0 to 1, a verdict (pass or fail), and an optional reason. The scorer
  decides what passes: 0.7 can pass one scorer and fail another.
- **Check.** A scorer made from a closure, added with `Eval::check`. It returns `true` or `false`,
  or a whole score.
- **Error.** No verdict could be reached: the subject failed, or a scorer did (a judge model that
  timed out). An error is counted apart from passes and fails.
- **Skipped.** A scorer can apply to only some cases. Runs of other cases are skipped by it, and
  left out of its numbers.
- **Mean.** The average score over the cases. Each case first averages its own trials, so every
  case weighs the same.
- **Pass rate.** The share of scored runs that passed.
- **Interval.** A 95% confidence interval for the mean: the range it would probably fall in with
  many more cases like these.
- **Metric.** A number of your own for each run, such as tokens or cost. It's summed and averaged,
  not judged.
- **Tag.** A label on a case, such as `billing` or `hard`. Reports give a mean for each tag, and
  scorers can apply to cases with certain tags only.
- **Group.** Cases that aren't independent, such as several questions about one document, can
  share a group. The statistics then count the group once.
- **Baseline.** An earlier report to compare against, usually from the version in production.

## What happens when you call `run`

1. The eval checks that case ids are unique, and scorer and metric names too. If not, it returns
   an error before running anything.
2. It runs the subject on every trial of every case, in order: all the trials of the first case,
   then the next. With `concurrency`, several run at once.
3. As soon as a run's output is ready, every scorer that applies to the case scores it, one after
   the other. The run counts towards the concurrency limit until its last scorer is done.
4. The report lists the runs case by case and trial by trial, whatever order they finished in,
   and works out each scorer's numbers.

Nothing is spawned. All the runs share the task that awaits `run`, so the subject doesn't have to
be `Send` and the crate doesn't need a runtime of its own. Waiting on models overlaps; computing
doesn't.

## What it doesn't do

evaluate is a library, not a platform. It doesn't call models, store results in a database, host
a dashboard or run on a schedule. Your code does the calling, and a report can be printed, read
from code, or saved as JSON. That keeps it small and makes it fit wherever Rust runs: a test, a
binary, a CI job.
