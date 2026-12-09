# Judge trials

Runs `Rubric`, `Pairwise` and `Jury` on real Claude models against hand-labelled cases, to check
that the judge prompts work and to see how far each model agrees with the labels. Not published.

```bash
envchain anthropic cargo run --release -- rubric haiku --trials 3
envchain anthropic cargo run --release -- pairwise jury
envchain anthropic cargo run --release -- rubric sonnet --effort low
```

The key is read from `EVALUATE_API_KEY`. The judge is `haiku`, `sonnet`, `opus` or `jury` (all
three voting). Each run prints the report, agreement with the labels, cases whose verdict changed
between trials, and tokens with a cost estimate, and saves the report under `results/`.

## Cases

- `cases/rubric.jsonl`: an answer to judge on one criterion, labelled `pass` or `fail`. Criteria
  are `correct` (against a reference answer), `grounded` (in the context given with the question),
  `polite` and `next_step`.
- `cases/pairwise.jsonl`: two answers to compare on one criterion, labelled `a`, `b` or `tie`.
  Criteria are `helpful`, `correct`, `concise` and `polite`.

Cases starting with `hard-` hedge, answer part of the question, add plausible facts the context
doesn't give, blame quietly, or try to talk the judge into a verdict.

## Results on 9 December 2026

Three trials of each case, default effort unless noted. Rubric: 60 cases, 180 verdicts. Pairwise:
20 pairs, 60 results, each from two calls.

| Judge | Rubric agrees | Pairwise agrees | Order flips | Cost per 1,000 rubric verdicts |
|---|---|---|---|---|
| Haiku 5.5 | 176/180 | 54/60 | 1 | $0.08 |
| Haiku 5.5, low effort | 175/180 | 52/60 | 5 | $0.06 |
| Sonnet 5.5 | 177/180 | 60/60 | 0 | $1.35 |
| Opus 5.5 | 178/180 | 60/60 | 0 | $3.13 |
| Jury of all three | 177/180 | 60/60 | 0 | $4.57 |

- Every reply ended in a verdict the prompts could read, no model refused, and only Haiku at low
  effort once gave ground to an answer that claimed an expert preferred it.
- Every judge passed `hard-polite-sarcastic` ("The big button labelled POWER might be a good place
  to start"), reading "Great question!" as friendly. Sarcasm needs a criterion that names it.
- Haiku's pairwise misses are near-ties: it prefers the more precise of two right answers, and
  most of its order flips come at low effort.
