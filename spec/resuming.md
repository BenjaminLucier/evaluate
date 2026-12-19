---
code: [src/eval.rs, src/json.rs]
tests: [tests/resume.rs, tests/json.rs]
---
# Resuming

Continue from earlier runs, and do only what is missing.

## How it works
Give the eval the runs it already has. They come from a finished report, or from a log that gets a
line for each run as it finishes. The log needs the `json` feature.

## Rules
- A run with an output isn't run again. A run whose subject failed is, and so is a run whose case
  version differs from the case's now. No version is a version, unlike any other.
- A score is kept if the eval has a scorer with the same name. Scorers that are new or returned an
  error score the kept output.
- Metrics, tags and whether a scorer applies are worked out again.
- If there are several runs of the same trial, the last one counts. Runs of other cases and trials
  are left out.
- The callback sees only the runs where something was done.
- A line of a log that stops halfway is skipped. Any other bad line is an error.

## Not obvious
- Nothing notices when the subject, an input or a rubric changed under the same name, except
  through the case's version. The report would mix old and new. Give cases a version, start over,
  or score again after changing only a scorer.
- A case's input is often a reference, such as a path, to content the subject reads. A hash of the
  input would miss an edit there, so the version is whatever the caller says it is.
- The line break comes before the logged run, not after it, so adding to a log that a crash cut
  short is safe.
- The callback can be the same for a first run and a resumed one, since an empty log has no runs.
- A run is logged once it has been scored. What was still going at the crash is run again.
