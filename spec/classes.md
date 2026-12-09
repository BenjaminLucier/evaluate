---
code: [src/classes.rs]
tests: [tests/classes.rs]
---
# Classes

See how well a subject sorts inputs into any number of classes, such as a router choosing a team.

## How it works
Give the report the cases, whose expected values are the right classes, and a function that reads
the class from an output. The result is a confusion matrix: how many runs of each right class got
each predicted class. From it come the accuracy, each class's precision, recall and F1, the macro
F1, Cohen's kappa and the cases that got a wrong class.

## Rules
- Every trial counts as a run.
- Runs whose subject failed are left out, and so are runs of cases that aren't given or have no
  expected value.
- A measure that would divide by zero has no value.
- Macro F1 is the mean F1 of the classes that are some run's right class.
- Printing shows the measures, each class's line, the matrix with the right classes down the side,
  and the wrong cases.

## Not obvious
- Classes come from the outputs, not from the scorers, so this needs no scorer. Any scorer still
  runs as usual, such as `ExactMatch` for the accuracy with its interval.
- A class the model made up, such as a typo, shows up in the matrix. It isn't averaged into the
  macro F1, but the runs that got it lower their right class's recall.
- Accuracy can mislead when one class is common. Kappa and macro F1 don't.
- For two classes, a pass and a fail, `Report::agreement` says more.
