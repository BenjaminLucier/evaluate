# evaluate

Evaluation harness for LLM applications and agents.

[Book](https://benjaminlucier.github.io/evaluate/) · [API docs](https://docs.rs/evaluate) ·
[Recipes](https://docs.rs/evaluate/latest/evaluate/recipes/) ·
[How it behaves](https://github.com/BenjaminLucier/evaluate/tree/main/spec) · [Changelog](CHANGELOG.md)

> **Status:** experimental, `0.0.x`. Every release may break the API.

Test prompts, chains and agents from your own Rust code. Give it cases, the thing you're testing and
some scorers, and it tells you how often the answers are good, which ones aren't and why.

- **Your types.** Inputs, outputs and expected values are your own structs, checked by the compiler.
- **Your setup.** Evals are plain async code in a test or a binary. There is no runner, no async
  runtime and no model client: any provider works, and the only required dependency is `thiserror`.
- **Numbers you can trust.** Means come with a confidence interval, timeouts don't count as wrong
  answers, and comparisons tell a real change from chance.

## Quick start

```sh
cargo add evaluate
cargo add tokio --features macros,rt-multi-thread
```

```rust
use evaluate::{Case, Contains, Error, Eval};

async fn ask(question: &&str) -> Result<String, Error> {
    // Call your model here. `Error::subject` wraps any error it returns.
    Ok(format!("{question} It's Paris."))
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let cases = [
        Case::new("france", "What is the capital of France?").with_expected("Paris"),
        Case::new("japan", "What is the capital of Japan?").with_expected("Tokyo"),
    ];

    let report = Eval::new(cases, ask)
        .scorer(Contains)
        .check("short", |run| run.output.len() < 200)
        .trials(3)
        .concurrency(4)
        .run()
        .await?;

    println!("{report}");
    Ok(())
}
```

```text
contains: mean 0.500 (95% CI 0.100-0.900), passed 3/6 (50.0%)
  failing: japan
short: mean 1.000 (95% CI 0.289-1.000), passed 6/6 (100.0%)
```

Print it with `{report:#}` to see why each run failed. The interval is wide because two cases say
little about the next one. Cases that pass or fail together, such as questions about one document,
can share a group with `with_group`, and then each group counts once.

## Agents

Return what the agent did along with its answer, and check both. `ToolCalls` checks the calls
exactly, in order, in any order, or for the ones that must be there:

```rust
use evaluate::{Case, Contains, Error, Eval, Report, ToolCalls, on};

struct Reply {
    text: String,
    tools: Vec<String>,
    tokens: u32,
}

async fn agent(_question: &&str) -> Result<Reply, Error> {
    // Call your agent here.
    Ok(Reply { text: "It's Paris.".into(), tools: vec!["search".into()], tokens: 120 })
}

async fn searches_first() -> Result<Report<Reply>, Error> {
    let cases = [Case::new("france", "What is the capital of France?").with_expected("Paris")];

    Eval::new(cases, agent)
        .scorer(on(|reply: &Reply| &reply.text, Contains))
        .check("searched", |run| ToolCalls::includes().compare(&run.output.tools, &["search"]))
        .metric("tokens", |run| f64::from(run.output.tokens))
        .run()
        .await
}
```

The recipes show how to let a call's arguments vary, and how to check the state an agent left
behind instead of the calls it made.

## A model as judge

A `Rubric` asks a model whether an output meets a criterion. The judge is any async function from
prompt to reply:

```rust
use evaluate::{Case, Error, Eval, Report, Rubric};

async fn judge(_prompt: &str) -> Result<String, Error> {
    // Call your judge model here.
    Ok("It apologises.\nPASS".into())
}

async fn support_replies() -> Result<Report<&'static str>, Error> {
    let cases = [Case::<&str>::new("late", "Where is my order?")];
    let support_bot = async |_: &&str| Ok("Sorry about the wait! It arrives tomorrow.");

    Eval::new(cases, support_bot)
        .scorer(Rubric::new("polite", "The reply is polite and takes the blame.", judge))
        .run()
        .await
}
```

To find out whether the judge is any good, `Report::agreement` compares it with your own labels.
It gives intervals on how many good and bad answers the judge gets right, and can take the judge's
mistakes back out of a pass rate it gave elsewhere.
A `Jury` of several judges, best from different models, votes and makes fewer mistakes.

`Pairwise` asks the judge which of two answers is better instead, such as the new version's and the
current one's. It asks in both orders, since judges tend to prefer whichever answer comes first.

## Did it get better?

Compare with an earlier report, for example after changing the prompt:

```rust
use evaluate::{Report, Verdict};

fn got_worse(report: &Report<String>, baseline: &Report<String>) -> bool {
    let comparison = report.compare(baseline);
    println!("{comparison}");
    comparison.scorers().iter().any(|scorer| scorer.verdict() == Some(Verdict::Worse))
}
```

```text
metadata prompt: v1 -> v2
polite: mean 1.000 -> 0.850 (-0.150, 95% CI -0.275 to -0.025), worse (p = 0.0001, cases: 40,
runs: 120 -> 120)
  worse: refund, delay, angry, thanks, lost, late
```

For CI, a `Gate` fails on a drop, on errors over a budget and on cases that weren't compared. It
can allow a drop up to a margin, if the comparison shows the drop is no larger. The
[recipes](https://docs.rs/evaluate/latest/evaluate/recipes/) have a complete check.

Small evals miss real changes. `cases_to_detect` says how many cases it takes to notice a change of
a given size, and `cases_for_margin` how many for a mean that precise. After a first run, the
scorer's results work it out from the real scores.

## What's included

| | |
|---|---|
| **Scoring** | `ExactMatch`, `Contains`, `Within`, `Overlap`, `ValidJson`, `check` or your own |
| **Text** | `Similarity`: the same words, token F1, ROUGE-L or Levenshtein distance |
| **Meaning** | `Semantic`: cosine similarity of any model's embeddings, each text embedded once |
| **Judging** | `Rubric` for one answer and `Pairwise` for two, with one model or a `Jury` |
| **Agents and RAG** | `ToolCalls` for an agent's tools, `Retrieval` for hit rate, MRR and nDCG |
| **Classifiers** | A confusion matrix with precision, recall and F1 for each class |
| **Choosing what to score** | `on` for part of the output, `when` for some of the cases |
| **Text clean-up** | `normalize` for case, punctuation, articles and spaces, and SQuAD's own |
| **Combining scorers** | `all_of` and `at_least`, with a reason that names each part that failed |
| **Running** | Trials, a concurrency limit and a callback for progress |
| **Results** | Every run, with means by tag, reasons for failures and metrics such as cost |
| **Statistics** | Intervals, the size of a change, and groups of related cases counted once |
| **Planning** | How many cases for a margin of error, or to notice a change |
| **Reliability** | Flaky cases, and how often all (pass^k) or any (pass@k) of k trials pass |
| **Saving money** | `resume` an interrupted eval, or `rescore` saved outputs with a new rubric |
| **Files**, with the `json` feature | Cases from JSONL, a log of runs, and saved reports |

Timeouts, retries and handling panics are up to your code. The recipes show how.

## Roadmap

- `evaluate-cli`, to show, compare and export saved reports
- Multiple-choice questions, with the options rotated between trials
- More examples, including an agent built with rig

## Minimum Rust version

Rust 1.85.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this project by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions.
