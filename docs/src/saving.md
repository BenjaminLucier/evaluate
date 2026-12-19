# Saving, resuming and scoring again

Model calls cost money and time. With the `json` feature, evaluate can save a report, log each run
as it finishes, continue an interrupted eval, and score old outputs again without calling the
model.

```sh
cargo add evaluate --features json
```

The crate never opens files itself. Every function takes a reader or a writer, so the data can go
to a file, a buffer, or object storage.

## Saving a report

```rust,ignore
{{#rustdoc_include ../../examples/saving.rs:save}}
```

`write_json` saves every run: outputs, durations, tags, groups, scores, reasons, errors, metrics
and metadata. `Report::read_json` reads it back as the same report. The output type needs serde's
`Serialize` and `Deserialize`.

The means and pass rates aren't saved. They're worked out again from the runs, so they can't
disagree with them. A saved report has a format version, and one with another version is refused;
the format can change with any `0.0.x` release.

## Scoring again

Changed a rubric? Added a check? Was the judge down for half the runs? `rescore` applies an eval's
scorers to a saved report's outputs, without calling the subject:

```rust,ignore
{{#rustdoc_include ../../examples/saving.rs:rescore}}
```

```text
contains: mean 1.000 (95% CI 0.289-1.000), passed 2/2 (100.0%), 1 error
  errors: peru
  by tag: europe 1.000, asia 1.000
ends_with_full_stop: mean 1.000 (95% CI 0.289-1.000), passed 2/2 (100.0%), 1 error
  errors: peru
  by tag: europe 1.000, asia 1.000
3 calls so far
```

- Every scorer of the eval runs, and the old scores are dropped.
- Runs keep their output, trial and duration. A run whose subject failed stays an error.
- Expected values and tags come from the eval's cases, so you can fix them.
- The eval and the report need the same case ids, or nothing is scored.
- The result keeps the saved report's metadata, which says what made the outputs. Note what
  changed in the scoring with `set_metadata`.

This is also how to compare fairly after changing a rubric: score the baseline again too, so both
reports are judged the same way.

## Resuming

A long eval can be cut short by a crash, a closed laptop or a quota. Log each run as it finishes
with `run_with` and `Run::write_jsonl`, and `resume` continues from the log:

```rust,ignore
{{#rustdoc_include ../../examples/saving.rs:resume}}
```

```text
contains: mean 1.000 (95% CI 0.289-1.000), passed 2/2 (100.0%), 1 error
  errors: peru
  by tag: europe 1.000, asia 1.000
1 call to finish it
```

- A run with an output isn't run again. A run whose subject failed is, so resuming also retries
  errors.
- A score is kept when the eval has a scorer of the same name. New scorers, and scorers that
  returned an error, score the kept output.
- Adding cases or trials runs only what's new.
- A log line that stops halfway, as a crash leaves it, is skipped.

With a real file, one line both starts the eval and continues it:

```rust,ignore
let log = File::options().read(true).append(true).create(true).open("eval.jsonl")?;
let earlier = Run::read_jsonl(&log)?;

let report = Eval::new(cases, subject)
    .scorer(Contains)
    .resume(earlier, |run| run.write_jsonl(&log).expect("the log can be written"))
    .await?;
```

An empty log has no runs, so the first time this runs everything.

## What isn't noticed

Saved results are matched by case id and scorer name. Nothing notices when the subject, an input or
a rubric changed under the same name, so a resumed report could mix old and new. Start over after
changing the subject, and use `rescore` after changing only a scorer.

For cases that change one at a time, such as documents being edited, give each case a **version**:
a hash of its content, or of the file the subject reads. Resuming runs a case again when its
version differs from the one its earlier run was made with, and keeps the rest:

```rust,ignore
let case = Case::new(id, path).with_version(hash_of(&text));
```

Each run keeps its case's version, in saved reports and logs too. A run made before the case had
a version counts as a different version, so it is run again.
