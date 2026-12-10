# evaluate

**evaluate** tests prompts, chains and agents from your own Rust code. You give it cases, the
thing you're testing and some scorers. It tells you how often the answers are good, which ones
aren't and why, and whether a change made things better or worse.

```rust,ignore
{{#rustdoc_include ../../examples/first_eval.rs:eval}}
```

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

## What it's for

An LLM app can't be tested like ordinary code. The same input gives different answers on different
runs. "Correct" is often a matter of degree. And a change that fixes one case quietly breaks
another. An **eval** is the answer the field has settled on: run the app on a fixed set of cases,
score every answer, and look at the numbers. evaluate is a library for writing evals in Rust and
reading their results correctly.

## What makes it different

- **Your types.** Inputs, outputs and expected values are your own structs, checked by the
  compiler. An agent's output can be its answer, the tools it called and what it cost, all at
  once, and each scorer looks at the part it needs.
- **Your setup.** An eval is plain async code in a test or a binary. There is no runner, no
  config file, no async runtime and no model client. Any provider works, because you write the
  call. The only required dependency is `thiserror`.
- **Numbers you can trust.** Every mean comes with a confidence interval that holds up with few
  cases. Timeouts are counted apart from wrong answers. Comparisons pair cases up and tell a real
  change from chance. Related cases can be grouped so they count once. Each of these was checked
  in simulation before it shipped.

## What's in the box

| | |
|---|---|
| **Scoring** | `ExactMatch`, `Contains`, `Within`, `Overlap`, `ValidJson`, checks, or your own |
| **Text** | `Similarity`: same words, token F1, ROUGE-L, Levenshtein; `normalize` for clean-up |
| **Meaning** | `Semantic`: cosine similarity of any model's embeddings, each text embedded once |
| **Judging** | `Rubric` for one answer, `Pairwise` for two, with one model or a `Jury` |
| **Agents and RAG** | `ToolCalls` for an agent's tools, `Retrieval` for hit rate, MRR and nDCG |
| **Classifiers** | A confusion matrix with precision, recall and F1 for each class |
| **Combining** | `on` for part of the output, `when` for some cases, `all_of` and `at_least` |
| **Results** | Every run, means by tag, reasons for failures, flaky cases, pass^k, metrics |
| **Comparing** | Paired differences with intervals, p-values, verdicts, and a `Gate` for CI |
| **Judges' quality** | Agreement with your labels, and pass rates corrected for its mistakes |
| **Planning** | How many cases for a margin of error, or to notice a change |
| **Files** (`json`) | Cases from JSONL, logs of runs to resume from, and saved reports |

## How to read this book

[Your first eval](first-eval.md) gets something running in five minutes, and
[How the pieces fit](concepts.md) names the parts. **Writing evals** covers one kind of scoring
per page; read the ones you need. **Reading the results** explains every number a report prints,
and how to use them in CI. **Under the hood** gives the formulas and the reasons behind the
design, for when you want to know why a number is what it is.

Every example in this book is a program in the repository's
[`examples/`](https://github.com/BenjaminLucier/evaluate/tree/main/examples) folder, and every
output shown is what it prints. Click the eye icon on a code block to see the whole program, and
run it with `cargo run --example <name>`. The examples stand in for models with plain functions,
so they run offline and give the same output every time.

The [API documentation](https://docs.rs/evaluate) has every type and method.
[`spec/`](https://github.com/BenjaminLucier/evaluate/tree/main/spec) states each feature's rules
precisely, one page per feature.

> **Status:** experimental, `0.0.x`. Every release may break the API. The book describes the
> repository as it is today.
