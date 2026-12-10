# Retrieval

A RAG app answers from documents it finds. If the search misses the right document, no prompt can
save the answer. So test the search on its own: give each case the documents that should be
found, and score the ranking the search returns.

```rust,ignore
{{#rustdoc_include ../../examples/retrieval.rs:eval}}
```

```text
hit@3: mean 0.667 (95% CI 0.205-0.938), passed 2/3 (66.7%)
  failing: care
recall@3: mean 0.500 (95% CI 0.000-1.000), passed 1/3 (33.3%)
  failing: sizes, care
mrr: mean 0.500 (95% CI 0.000-1.000), passed 1/3 (33.3%)
  failing: sizes, care
ndcg@3: mean 0.462 (95% CI 0.000-1.000), passed 1/3 (33.3%)
  failing: sizes, care
```

The output is the ranking, best first. The expected value lists the relevant results, in any
order. The two only need to compare equal, so the ranking can hold whole documents and the expected
value their ids, if you implement `PartialEq` between them.

## The four measures

| Scorer | Per case | The mean is |
|---|---|---|
| `Retrieval::hit_at(k)` | 1 if any of the first k results is relevant, else 0 | the hit rate |
| `Retrieval::recall_at(k)` | the share of relevant results among the first k | mean recall@k |
| `Retrieval::reciprocal_rank()` | 1 over the rank of the first relevant result, 0 if none | MRR |
| `Retrieval::ndcg_at(k)` | the first k compared with the best possible order | mean nDCG@k |

In the example, `sizes` found one of its two documents, in second place: recall 0.5, reciprocal
rank 0.5, and nDCG 0.39. `care` found nothing.

Which to use:

- **hit@k** when one relevant document is enough to answer, and k is how many you pass the model.
- **recall@k** when the answer needs all of them.
- **MRR** when the top result matters most, as in a search box.
- **nDCG@k** for the quality of the whole order.

Only a perfect score passes unless you lower the bar with `passing_at`, so for graded measures the
mean says more than the pass rate.

## Details

- A result that appears twice counts only where it first appears.
- nDCG treats every relevant result as equally relevant.
- A case without an expected value fails. A case that expects nothing is skipped, since there's
  nothing to find.
- Each measure is a scorer, so it gets an interval, a comparison with a baseline and a place in a
  gate like any other.

Whether the final answer sticks to the documents it was given is a different question, for a
[rubric](judges.md).
