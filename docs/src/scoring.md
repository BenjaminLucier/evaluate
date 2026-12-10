# Scoring

A **scorer** looks at one output and gives a **score**: a value from 0 to 1, a pass or a fail, and
optionally a reason. Each scorer judges every output on its own, and the report sums them up.

## Scores

```rust,ignore
use evaluate::Score;

Score::pass()                                   // 1, passed
Score::fail("missing the order number")         // 0, failed, with a reason
Score::new(0.8, true)?                          // any value from 0 to 1, with a verdict
Score::new(0.8, true)?.with_reason("one typo")  // a reason on a pass, too
```

The value and the verdict are separate on purpose. The **scorer** decides what passes, so a
similarity of 0.7 can pass one scorer and fail a stricter one. The report's **mean** uses the
values and its **pass rate** uses the verdicts.

A value that's NaN or outside 0 to 1 can't be made: `Score::new` returns an error instead of
clamping. A judge that answers "7" on a scale of 10 would otherwise become a perfect score.

## Built-in scorers

| Scorer | Passes when | Needs |
|---|---|---|
| `ExactMatch` | the output equals the expected value | `O: PartialEq<E>` |
| `Contains` | the output contains the expected text (case matters) | text on both sides |
| `Within::absolute(t)`, `::relative(s)` | a number is close enough to the expected one | numbers |
| `Overlap::precision()`, `recall()`, `f1()` | a list shares enough items with the expected list | lists |
| `ToolCalls::exact()` and others | an agent called the expected tools | lists; see [Agents](agents.md) |
| `Retrieval::hit_at(k)` and others | a ranking finds the relevant results | lists; see [Retrieval](retrieval.md) |
| `Similarity::token_f1()` and others | text is close enough to the expected text | text; see [Text and meaning](text.md) |
| `Semantic::new(model, threshold)` | text means the same, by embeddings | text; see [Text and meaning](text.md) |
| `ValidJson::any()`, `ValidJson::<T>::new()` | the output parses as JSON, or as `T` | the `json` feature |
| `Rubric`, `Pairwise` | a judge model says so | see [A model as judge](judges.md) |

All of them except `ValidJson` fail a case that has no expected value, with a reason saying so.

Numbers get a reason that says how far off they were:

```rust,ignore
{{#rustdoc_include ../../examples/scoring.rs:numbers}}
```

```text
within: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%)
  failing:
    body, trial 1: 36.6 is 0.4 away from 37
```

## Checks

Most evals need a rule or two of their own. `check` turns a closure into a scorer. It gets the
run, with `run.case`, `run.output`, `run.duration` and `run.trial`, and returns either a `bool` or
a whole `Score`:

```rust,ignore
{{#rustdoc_include ../../examples/scoring.rs:checks}}
```

```text
not_empty: mean 1.000 (95% CI 0.289-1.000), passed 2/2 (100.0%)
  by tag: creative 1.000
three_lines: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%)
  failing:
    greeting, trial 1: expected 3 lines, got 1
  by tag: creative 1.000
```

Return a `Score` when a reason would help whoever reads the failures. `true` and `false` are worth
1 and 0.

Checks are also how to use the scorers' `compare` methods on part of an expected value. `Overlap`,
`ToolCalls`, `Retrieval` and `Similarity` can compare two values directly, which helps when the
expected value is a struct holding several things. [Agents](agents.md) has an example.

## Some cases only

`when` limits a scorer to the cases a closure picks. Runs of other cases are **skipped**: counted
apart and left out of that scorer's numbers. It keeps the scorer's name.

`all_of` makes one scorer from several that must all pass, with a reason that names each part that
failed. `at_least(k, ...)` passes when at least `k` of the parts do.

```rust,ignore
{{#rustdoc_include ../../examples/scoring.rs:adapters}}
```

```text
contains: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%), 1 skipped
  failing:
    thanks, trial 1: the output does not contain "Merci beaucoup"
close_match: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%), 1 skipped
  failing:
    thanks, trial 1: contains: the output does not contain "Merci beaucoup"
      token_f1: missing "beaucoup"
```

The haiku has nothing to match, so both scorers skip it rather than failing it.

How combined scores work:

- The parts are a tuple of up to 8 scorers, or a `Vec` of scorers of one type.
- The value is the k-th highest of the parts' values: the lowest for `all_of`.
- Parts that don't apply to a case are left out, and the whole applies when any part does.
- An error in any part is an error for the whole, naming the part.

Combined parts aren't in the report on their own. To see each part's pass rate as well, add them
as scorers too.

## Part of the output, another name

Two more adapters:

- **`on(part, scorer)`** has a scorer judge one part of the output. An agent's output might be a
  struct with the answer, the tool calls and the token count; `on(|reply: &Reply| &reply.text,
  Contains)` checks the answer only. It keeps the scorer's name.
- **`named(name, scorer)`** gives a scorer another name, for two of the same kind in one eval, such
  as `ToolCalls` on two lists.

```rust,ignore
use evaluate::{Contains, ToolCalls, named, on};

Eval::new(cases, agent)
    .scorer(on(|reply: &Reply| &reply.text, Contains))
    .scorer(named("calls", on(|reply: &Reply| &reply.tools, ToolCalls::includes())))
```

## Your own scorer

For a scorer you'll reuse, or one that needs state, implement `Scorer`. It has a name, an async
`score`, and optionally `applies_to`:

```rust,ignore
use evaluate::{Context, Error, Score, Scorer};

/// Passes outputs of at most this many bytes.
struct MaxLen(usize);

impl<I, E> Scorer<I, String, E> for MaxLen {
    fn name(&self) -> &str {
        "max_len"
    }

    async fn score(&self, context: Context<'_, I, String, E>) -> Result<Score, Error> {
        let len = context.output.len();
        Ok(if len <= self.0 {
            Score::pass()
        } else {
            Score::fail(format!("{len} bytes, over the limit of {}", self.0))
        })
    }
}
```

`score` is async so a scorer can call a model or a service. If it can't reach a verdict, such as a
judge that timed out, return `Error::scorer(...)`. The run then counts as an error for that scorer
only; the others still judge the output.

## Scoring outside an eval

A scorer works on its own too, for a unit test or on live traffic. `Context::new` makes what it
needs from a case and an output:

```rust,ignore
use evaluate::{Case, Contains, Context, Scorer};

let case = Case::new("live", ()).with_expected("Paris");
let score = Contains.score(Context::new(&case, &reply)).await?;
```

## What there isn't

- **No regular expression scorer.** It would add a dependency for what a check does in one line
  with the `regex` crate.
- **No pass threshold on the report.** The scorer decides what passes, before the results are in.
  To try a different bar, score the saved outputs again with a new scorer:
  [Saving, resuming and scoring again](saving.md).
- **One score per scorer.** A judge that rates several things in one call would save money, but
  each criterion is its own scorer for now.
