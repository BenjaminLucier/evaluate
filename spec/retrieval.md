---
code: [src/retrieval.rs]
tests: [tests/retrieval.rs]
---
# Retrieval

Score a ranked list of results, such as the documents a search found for a RAG app, against the
results the case expects to find.

## How it works
The output is the ranking, best first, and the expected value lists the relevant results. Four
measures are built in: hit@k, recall@k, reciprocal rank and nDCG@k. Each is a scorer, so a report
gives its mean, interval and comparison with a baseline like any other.

## Rules
- hit@k is 1 when any of the first k results is relevant, and 0 otherwise. Its mean is the hit
  rate.
- recall@k is the share of the relevant results among the first k.
- Reciprocal rank is 1 over the rank of the first relevant result, or 0 if none is found. Its mean
  is the mean reciprocal rank, so the scorer is called `mrr`.
- nDCG@k compares the first k results with the best possible order, where all relevant results
  come first. Every relevant result is worth the same.
- A result that appears twice counts only where it first appears.
- Only a perfect score passes unless the threshold is lowered.
- A case without an expected value fails. A case that expects nothing is skipped, since there is
  nothing to find.
- Results only need to compare equal, so the ranking can be documents and the expected value ids
  if the types allow it.

## Not obvious
- Whether the answer sticks to the documents it was given is a question for a rubric, not for
  these measures.
- nDCG@k with more relevant results than k can still be 1: it only asks for the best k.
- Every relevant result counts the same. Grades of relevance would need an expected value with a
  grade per result, which doesn't fit a list.
