# Gates for CI

A comparison describes; a **gate** decides. `Gate` turns a comparison with a baseline into a pass
or a list of reasons to fail, for a check in CI.

```rust,ignore
{{#rustdoc_include ../../examples/compare.rs:gate}}
```

```text
the gate fails:
correct: worse (p = 0.0313)
```

## What fails by default

`Gate::new()` fails a scorer when:

- its verdict is **worse**;
- **any run ended in an error** for it in the new report;
- **any case wasn't compared**, because it has no score in one of the reports;
- it **compared no case at all**.

Every way a scorer falls short is listed, one per line, so a scorer can fail several ways at once.
Metrics aren't checked. Exit codes are up to your code.

Errors and uncompared cases fail by default because comparisons leave errors out. A gate that only
looked for "worse" would pass an outage: if nine of ten runs time out, the tenth still compares.

## Loosening it

| Setting | Effect |
|---|---|
| `.errors(0.02)` | allows errors in up to 2% of each scorer's runs |
| `.allow_uncompared()` | allows cases that weren't compared, as long as some were |
| `.margin(0.02)` | allows a drop of up to 0.02 in each mean, if the comparison can show the drop is no larger |

## Tightening it

`.same("judge")` fails the gate when the metadata under `judge` differs from the baseline's, or
only one of them has it. Use it for what has to match for the comparison to mean anything. A judge
is the usual one: a stricter model fails outputs a lenient one passed, which looks just like a
regression in the subject. Note the judge's model with `.metadata("judge", model)` when running the
eval.

## The margin

Without a margin, the gate fails on a verdict of worse. Small evals rarely reach one, so most
real drops slip through.

With a margin, the question turns around. The gate fails unless the low end of the difference's
interval stays above minus the margin: the comparison has to **show** that any drop is smaller
than the margin. In statistics this is a non-inferiority test. It's stricter as well as looser:

- A drop that's surely real but smaller than the margin passes.
- A comparison of too few cases fails even if nothing changed, because it can't show that a drop
  is small.

That makes a margin the honest choice for CI, and it ties the number of cases to the precision you
ask for. Pick the margin first, then ask [how many cases](sample-size.md) it takes. With 40 cases,
the example above has an interval of -0.275 to -0.025, so it would pass only with a margin above
0.275.

## A complete check

Save a good report, commit it, and compare with it in CI:

```rust,ignore
use evaluate::{Gate, Report};

fn gate(report: &Report<String>) -> Result<(), Box<dyn std::error::Error>> {
    let baseline = Report::<String>::read_json(std::fs::File::open("baseline.json")?)?;
    let comparison = report.compare(&baseline);
    println!("{report:#}\n\n{comparison}");

    // A timeout in 50 runs is fine, and so is a drop of up to 0.02 in any mean, but only if the
    // comparison can show that it is no larger.
    Gate::new().errors(0.02).margin(0.02).check(&comparison)?;
    Ok(())
}
```

When a change is meant to move the scores, update the baseline in the same pull request, so
reviewers see the new numbers next to the change.

## Running live evals in CI

Evals that call real models cost money and need keys. Some patterns that work:

- Run them in a separate job or on a schedule, not on every push.
- Keep them in a binary or behind an `#[ignore]`d test, so `cargo test` stays offline.
- Save each run's report as an artefact, so a failure can be read and the outputs scored again
  without paying twice.
