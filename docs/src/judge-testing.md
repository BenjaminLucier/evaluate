# Testing a judge

A judge model makes mistakes, and an eval that relies on it inherits them. Before trusting a
judge, check it against your own verdicts on some answers. evaluate treats your labels as just
another scorer, so this needs nothing new: a check that passes when your label says "good".

## Agreement

Label some answers yourself, score them with the judge and a check that reads your label, and ask
the report how often they agree:

```rust,ignore
{{#rustdoc_include ../../examples/agreement.rs:labels}}
```

```rust,ignore
{{#rustdoc_include ../../examples/agreement.rs:judge}}
```

```text
polite against human: agreed on 10/12 (83.3%), kappa 0.657, Scott's pi 0.657
  passed 6/7 good (95% CI 49-97%) and failed 4/5 bad (95% CI 38-96%)
  Youden's J 0.657
  wrongly passed: a10
  wrongly failed: a07
```

The judge is hidden from your labels with `without_expected()`; otherwise it would see the answer
key. In practice, label a saved report's answers and score it again with `Eval::rescore`, as the
[recipes](recipes.md#is-the-judge-any-good) show. Labels belong to answers, not questions: new
answers would need new labels.

## Reading it

Each run that both scored is one of four kinds:

| | Your label: good | Your label: bad |
|---|---|---|
| **Judge passed** | both pass | wrongly passed |
| **Judge failed** | wrongly failed | both fail |

- **Agreed on 10/12** is the accuracy. On its own it misleads: if 95% of answers are good, a judge
  that passes everything agrees 95% of the time and catches nothing.
- **Passed 6/7 good** is the **recall** (also called sensitivity): how many good answers the judge
  passes. **Failed 4/5 bad** is the **specificity**: how many bad answers it catches. Each comes
  with a 95% interval, and with 12 labels they're wide. Specificity is usually what matters most,
  and it needs enough bad answers to measure.
- **Kappa** (Cohen's) is agreement beyond what luck would give: 0 is chance, 1 is perfect. **Scott's
  pi** is similar but more cautious when nearly every answer is good, where kappa can look fine for
  a judge that misses most bad answers.
- **Youden's J** is recall plus specificity, minus 1: 0 for a judge no better than a coin, 1 for a
  perfect one. The printout warns when it's below 0.2.
- **Wrongly passed** and **wrongly failed** list the cases to read. Here the judge missed a curt
  reply and failed a polite apology.

`report.agreement(truth, scorer)` returns an `Agreement` with each of these as a method. Runs that
either scorer skipped or got an error for are left out, and every trial counts.

## Correcting a pass rate

A judge that passes bad answers makes a pass rate look better than it is. Once you know its recall
and specificity, you can take that back out of a pass rate it gave on other, unlabelled answers:

```rust,ignore
{{#rustdoc_include ../../examples/agreement.rs:correct}}
```

```text
judged 0.850, corrected Some(0.989), 95% CI Some((0.446, 1.000))
```

The correction is the Rogan–Gladen estimate from epidemiology, where it corrects disease rates for
imperfect tests. Its interval carries the doubt from both the labelled and the unlabelled answers,
and here it's very wide: 12 labels can't pin a judge down. In practice, label a hundred or more.

The correction only works if the labelled answers are like the others, such as a random sample of
them. There's no correction when Youden's J is below 0.2, because it would divide by almost
nothing; and comparing two subjects through one judge's correction can even reverse which is
better when J is small. Look at J first.

## Choosing a `Semantic` threshold

The same method picks a threshold for [`Semantic`](text.md#meaning-with-semantic). Score a labelled
report again with a few thresholds, each under its own name, and keep the one that agrees with your
labels best:

```rust,ignore
let report = Eval::new(cases, not_called)
    .check("human", |run| labels.contains(&(run.case.id.as_str(), true)))
    .scorer(named("at_0.75", Semantic::new(&embed, 0.75)))
    .scorer(named("at_0.85", Semantic::new(&embed, 0.85)))
    .rescore(saved)
    .await?;
for name in ["at_0.75", "at_0.85"] {
    println!("{}", report.agreement("human", name).expect("both scorers exist"));
}
```

The [recipes](recipes.md#is-the-judge-any-good) have the whole program.
