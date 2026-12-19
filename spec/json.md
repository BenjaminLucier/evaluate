---
code: [src/json.rs]
tests: [tests/json.rs]
---
# Datasets and saved reports

Keep cases in a file, and keep a report after the program ends.

## How it works
Both need the `json` feature, which is off by default. Cases are read from JSONL, one JSON object
per line. A report is written as one JSON document with every run in it, and reads back as the same
report.

## Rules
- A case has an `id` and an `input`, and can have `expected`, `tags`, a `group` and a `version`.
  Any other field is an error.
- An input or expected value can be any type that serde can read.
- Blank lines in a dataset are skipped.
- The first bad case stops the reading, and the error names its line.
- A report reads back with the same runs, outputs, durations, tags, groups, case versions, scores,
  reasons, errors, metrics and metadata.
- A saved report is refused if a score is outside 0 to 1, a run has more or fewer outcomes than
  there are scorers or values than there are metrics, a case's runs aren't together, or two scorers
  or metrics share a name.
- A report saved before 0.0.11 reads as one without tags and metrics, and one saved before 0.0.18
  as one without groups, and one saved before 0.0.25 as one without case versions. A run without a
  group or a case version is saved without the field.
- A saved report has a format version. A report with another version, or none, is refused.

## Not obvious
- Unknown fields are refused because a misspelt `expected` would otherwise be a case without one.
- The crate reads from a reader and writes to a writer. Opening files stays with the caller.
- The mean and the pass rate aren't saved. They're added up again from the runs, so they can't
  disagree with them.
- The format can change with any `0.0.x` release. There is no conversion: run the eval again.
