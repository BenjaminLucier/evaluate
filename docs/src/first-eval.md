# Your first eval

This page builds a small eval, runs it and reads what it prints. It takes about five minutes.

## Install

evaluate needs Rust 1.85 or newer. It brings no async runtime, so add one too. These examples use
tokio, but any runtime works.

```sh
cargo add evaluate
cargo add tokio --features macros,rt-multi-thread
```

## The subject

The **subject** is the thing you're testing: a prompt, a chain, an agent, anything that turns an
input into an output. To evaluate it, it only has to be an async function that takes a reference
to an input and returns `Result<Output, Error>`.

```rust,ignore
{{#rustdoc_include ../../examples/first_eval.rs:subject}}
```

In a real eval this function calls your model. Here it's a `match`, so the example runs offline.
It gets one answer exactly right, one right but wordy, one wrong, and one times out.

Returning an error is how a subject says "there is no answer to score": a timeout, a refused
request, a provider that's down. `Error::subject` wraps any error type.

## The eval

```rust,ignore
{{#rustdoc_include ../../examples/first_eval.rs:eval}}
```

Each **case** has an id, an input and, usually, an expected value. The eval runs the subject on
every case, then hands each output to every **scorer**:

- `ExactMatch` passes when the output equals the expected value.
- `Contains` passes when the output contains the expected text.
- `check` turns a closure into a scorer. This one passes answers of at most 20 bytes.

`run()` returns a **report**. Printing it gives a summary.

## Reading the summary

```text
exact_match: mean 0.333 (95% CI 0.062-0.795), passed 1/3 (33.3%), 1 error
  failing: japan, australia
  errors: peru
contains: mean 0.667 (95% CI 0.205-0.938), passed 2/3 (66.7%), 1 error
  failing: australia
  errors: peru
short: mean 0.667 (95% CI 0.205-0.938), passed 2/3 (66.7%), 1 error
  failing: japan
  errors: peru
```

There is one block per scorer, in the order they were added. Take `contains`:

- **`mean 0.667`** is the average score. These scorers give 1 for a pass and 0 for a fail, so it's
  the share that passed. Other scorers give scores in between.
- **`95% CI 0.205-0.938`** is the confidence interval: where the mean would probably land if you
  ran many more cases like these. Three cases say little about the next hundred, so it's wide.
  [Reports](reports.md) explains how to read it, and [How many cases](sample-size.md) how to make
  it narrower.
- **`passed 2/3`** counts runs. Only three runs were scored, not four.
- **`1 error`**: the `peru` run timed out. An error isn't a wrong answer. It says nothing about how
  good the answers are, so it is left out of the mean and the pass rate and counted on its own. An
  outage won't make your prompt look worse; a gate in CI will still catch it.
- **`failing`** and **`errors`** list the case ids, so you know where to look.

The three scorers disagree, and that's the point of having several. `japan` gave the right city in
a full sentence: `contains` passes it, while `exact_match` and `short` don't.

## Why it failed

Print the report with `{report:#}` to see every failed run with its reason:

```rust,ignore
{{#rustdoc_include ../../examples/first_eval.rs:detail}}
```

```text
exact_match: mean 0.333 (95% CI 0.062-0.795), passed 1/3 (33.3%), 1 error
  failing:
    japan, trial 1: the output is not the expected value
    australia, trial 1: the output is not the expected value
  errors:
    peru, trial 1: the subject failed: the model timed out
contains: mean 0.667 (95% CI 0.205-0.938), passed 2/3 (66.7%), 1 error
  failing:
    australia, trial 1: the output does not contain "Canberra"
  errors:
    peru, trial 1: the subject failed: the model timed out
short: mean 0.667 (95% CI 0.205-0.938), passed 2/3 (66.7%), 1 error
  failing:
    japan, trial 1
  errors:
    peru, trial 1: the subject failed: the model timed out
```

The check gave no reason, so none is shown. A check can return a whole `Score` with a reason
instead of `true` or `false`; [Scoring](scoring.md) shows how.

## Where to go next

- Run each case several times with `.trials(5)`, since models vary from run to run, and call
  several at once with `.concurrency(8)`: [Running the subject](running.md).
- Keep cases in a JSONL file: [Cases and datasets](cases.md).
- Have a model judge what code can't, such as tone: [A model as judge](judges.md).
- Compare with yesterday's results and fail CI on a real drop: [Comparing versions](comparing.md)
  and [Gates for CI](ci.md).
