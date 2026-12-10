---
cover: [src]
---
# evaluate

Evaluation harness for LLM applications and agents.

- [Running an eval](running.md): cases, subjects, trials and failed runs
- [Scoring](scoring.md): what a score is, the built-in scorers, tool calls, checks and your own
- [Judging with a model](judging.md): rubrics, judges, juries and how a verdict is read
- [Side-by-side judging](pairwise.md): which of two answers is better, asked in both orders
- [Retrieval](retrieval.md): hit rate, recall, reciprocal rank and nDCG of a ranking
- [Reports](reports.md): the mean, its interval, groups of related cases, results by tag, metrics
  and the failing cases
- [Resuming](resuming.md): continue an interrupted eval, or retry its errors
- [Scoring again](rescoring.md): other scorers on the outputs of an earlier report
- [Agreement](agreement.md): test a judge against your own labels
- [Classes](classes.md): a confusion matrix and its measures, for any number of classes
- [Comparing with a baseline](compare.md): what got better or worse, and what could be chance
- [Gates](gate.md): whether a comparison is good enough for CI to pass
- [How many cases](sample-size.md): cases for a margin of error, or to notice a change
- [Datasets and saved reports](json.md): cases from JSONL, and reports to and from JSON
