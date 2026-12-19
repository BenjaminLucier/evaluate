# Cases and datasets

A **case** is one input to test. The set of cases is the most important part of an eval: the
numbers can only be as good as the cases behind them.

## A case

```rust,ignore
use evaluate::Case;

let case = Case::new("france", "What is the capital of France?")
    .with_expected("Paris")
    .with_tag("geography")
    .with_group("capitals-quiz");
```

| Field | What it's for |
|---|---|
| `id` | Names the case in reports and comparisons. Two cases of an eval can't share one. |
| `input` | What the subject runs on. Any type. |
| `expected` | What a good output looks like, for scorers that need it. Optional. |
| `tags` | Labels for slicing the report and choosing which scorers apply. |
| `group` | Marks cases that aren't independent of each other. Optional. |
| `version` | What the case's content was, so that [resuming](saving.md#what-isnt-noticed) redoes only the cases that changed. Optional. |

The fields are public, so you can also build a case as a struct literal or change one in place.

### Ids

Ids are how a comparison matches a case with the same case in an earlier report, so keep them
stable. Choose names that say what the case is (`refund-after-30-days`), not its position
(`case-17`), because positions move when cases are added.

If you change a case's input or expected value, also change its id. evaluate matches cases by id
and can't tell that the case under that id is now a different test.

### Inputs and expected values are your types

All cases of an eval share one input type `I` and one expected type `E`. They can be anything:

```rust,ignore
struct Ticket {
    subject: String,
    body: String,
    customer_tier: Tier,
}

struct ShouldRoute {
    team: Team,
    priority: Priority,
}

let case = Case::new("outage", ticket)
    .with_expected(ShouldRoute { team: Team::Ops, priority: Priority::Urgent });
```

Each scorer states what it needs: `ExactMatch` needs an output that can be compared with `E`,
`Contains` needs text on both sides, a check can read whatever it likes. If a scorer can't work
with your types, the code doesn't compile.

A case without an expected value leaves `E` at its default, `()`. When the compiler can't work out
`E` from the cases, name it: `Case::<&str>::new(...)`.

A scorer that needs an expected value **fails** a case that has none, with the reason "the case
has no expected value". It doesn't skip it: a gap in the data should show up, not disappear. To
leave some cases out of a scorer on purpose, use [`when`](scoring.md#some-cases-only).

### Tags

Tags label cases for two purposes. Reports give the mean for each tag, so you can see that
"refunds" are fine and "shipping" isn't. And `when` can apply a scorer to tagged cases only, such
as a creativity rubric to cases tagged `creative`. Tags never change what runs.

### Groups

Some cases aren't independent. Five questions about the same document, the turns of one
conversation, or three rewordings of one task tend to pass or fail together. Counting them as five
separate pieces of evidence makes the results look surer than they are.

Give such cases the same group and the statistics count each group once. A case without a group is
a group of its own, so grouping some cases and not others is fine.
[Reports](reports.md#groups) shows what changes, and [The statistics](statistics.md#groups) how.

## Many cases

`Eval::new` takes any iterator of cases, so build them however suits you: an array literal, a loop
over a directory of fixtures, or rows from your own database.

```rust,ignore
let cases = questions.iter().enumerate().map(|(i, (question, answer))| {
    Case::new(format!("q{i:03}"), question.clone()).with_expected(answer.clone())
});
```

### From a JSONL file

With the `json` feature, cases can come from JSONL: one JSON object per line, with `id` and
`input`, and optionally `expected`, `tags` and `group`. Input and expected values can be any type
serde can read.

```sh
cargo add evaluate --features json
```

```rust,ignore
{{#rustdoc_include ../../examples/saving.rs:dataset}}
```

Any other field is an error, because a misspelt `expected` would otherwise become a case without
one. The error names the line. Blank lines are skipped. `read_jsonl` takes a reader; opening the
file is up to you.

## Writing good cases

Some rules of thumb from practice:

- **Start from real failures.** Every bug report, bad review or surprising answer is a case. Evals
  built from what went wrong catch what matters.
- **Cover what users actually ask.** A random sample of real inputs beats a list you invented,
  because you'll invent the easy ones.
- **Include cases that should fail.** If a judge is in the loop, include bad answers too, or you
  can't tell whether it catches anything. See [Testing a judge](judge-testing.md).
- **Keep cases small and specific.** One case, one thing to get right. A case that tests three
  things at once fails for one of three reasons.
- **Expect more cases than you'd think.** Ten cases can't tell 70% from 90%.
  [How many cases](sample-size.md) works out how many you need.
