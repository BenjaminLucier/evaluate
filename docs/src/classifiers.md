# Classifiers

Some subjects pick one of a few classes: a router that sends a message to a team, a moderation
model, a sentiment tagger. `ExactMatch` gives the accuracy. `Report::classes` shows where the
mistakes go, as a **confusion matrix**.

```rust,ignore
{{#rustdoc_include ../../examples/classes.rs:eval}}
```

```text
exact_match: mean 0.857 (95% CI 0.464-0.990), passed 6/7 (85.7%)
  failing: m4

right 6/7 (85.7%), macro F1 0.867, kappa 0.788
  accounts: precision 0.667, recall 1.000, f1 0.800, 2 right
  billing: precision 1.000, recall 0.667, f1 0.800, 3 right
  shipping: precision 1.000, recall 1.000, f1 1.000, 2 right
  right     predicted:
            accounts  billing  shipping
  accounts         2        0         0
  billing          1        2         0
  shipping         0        0         2
  wrong: m4
```

`classes` takes the cases, whose expected values are the right classes, and a function that reads
the class from an output. It needs no scorer of its own.

## Reading it

- **The matrix**: right classes down the side, predicted classes across. The diagonal is correct.
  The 1 in row `billing`, column `accounts` is the invoice question sent to the wrong team.
- **Precision** of a class: of the runs given that class, the share that were right. `accounts` got
  3 runs and 2 belonged there: 0.667.
- **Recall** of a class: of the runs that belonged to it, the share that got it. `billing` had 3
  and got 2: 0.667.
- **F1**: the harmonic mean of the two.
- The number at the end of each line is how many runs have that class as the right one.
- **Macro F1**: the mean F1 over the classes, so a rare class counts as much as a common one.
- **Kappa** (Cohen's): agreement beyond what guessing by class frequency would give. 0 is no better
  than chance, 1 is perfect.

Accuracy misleads when one class is common: a router that sends everything to `billing` would be
right 3 times out of 7 here, and 95% of the time if 95% of messages were about billing. Macro F1
and kappa aren't fooled.

A class the model made up, such as a typo, shows in the matrix. It isn't averaged into macro F1,
but the runs that got it lower their right class's recall.

For two classes, pass and fail, [`Report::agreement`](judge-testing.md) says more.
