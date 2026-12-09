# evaluate

Evaluation harness for LLM applications and agents.

[API docs](https://docs.rs/evaluate) ·
[Recipes](https://docs.rs/evaluate/latest/evaluate/recipes/) ·
[How it behaves](https://github.com/BenjaminLucier/evaluate/tree/main/spec) · [Changelog](CHANGELOG.md)

> **Status:** experimental, `0.0.x`. Every release may break the API.

Give it cases, the thing you're testing and some scorers. It runs each case, scores each output and
reports the mean, the pass rate and the cases that failed.

## Scope

- **Cases** with an input, an optional expected value and tags.
- **Subjects:** any async closure or function, or your own type through the `Subject` trait.
- **Scorers:** `ExactMatch`, `Contains`, closures through `check`, and your own through the `Scorer`
  trait. `on` points a scorer at part of the output, `when` limits it to some cases and `named`
  renames it.
- **LLM as judge:** a `Rubric` asks a model whether an output meets a criterion. The model is any
  async closure or function from prompt to reply, or your own `Judge`.
- **Trials:** run each case several times, because models don't answer the same way twice.
- **Concurrency:** have several runs going at once, up to a limit you set.
- **Reports** to print or to read from code, with the output and scores of every run. Errors, such
  as timeouts, are counted apart from wrong answers.
- **Metadata**, such as the model and the prompt version, kept in the report.
- **Comparisons** with an earlier report, which tell a real change from the usual variation.
- **Rescoring:** change a rubric and score the outputs you already have, without calling your model
  again.
- **JSON**, with the `json` feature: read cases from JSONL, and save reports and load them again.

The crate opens no files or connections, brings no async runtime and has one dependency,
`thiserror`. The `json` feature adds serde and `serde_json`. Calling a model is your subject's job,
so any provider works.

## Example

```rust
use evaluate::{Case, Contains, Error, Eval, Report};

async fn capitals() -> Result<Report<&'static str>, Error> {
    let cases = [
        Case::new("france", "What is the capital of France?").with_expected("Paris"),
        Case::new("japan", "What is the capital of Japan?").with_expected("Tokyo"),
    ];

    // Call your model here.
    let subject = async |_question: &&str| Ok("It is Paris.");

    Eval::new(cases, subject).scorer(Contains).trials(3).concurrency(4).run().await
}
```

Await it on any runtime and print the report:

```text
contains: mean 0.500, passed 3/6 (50.0%)
  failing: japan
```

For an agent, return what it did along with its answer, and check both:

```rust
use evaluate::{Case, Contains, Error, Eval, Report, on};

struct Reply {
    text: String,
    tools: Vec<String>,
}

async fn searches_first() -> Result<Report<Reply>, Error> {
    let cases = [Case::new("france", "What is the capital of France?").with_expected("Paris")];

    // Call your agent here.
    let agent = async |_question: &&str| {
        Ok(Reply { text: "It is Paris.".into(), tools: vec!["search".into()] })
    };

    Eval::new(cases, agent)
        .scorer(on(|reply: &Reply| &reply.text, Contains))
        .check("searched", |run| run.output.tools.iter().any(|tool| tool == "search"))
        .run()
        .await
}
```

## Roadmap

- `evaluate-cli`
- Adapters for rig and ADK

## Minimum Rust version

Rust 1.85.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in this project by you, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions.
