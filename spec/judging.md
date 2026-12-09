---
code: [src/judge.rs]
tests: [tests/judge.rs]
---
# Judging with a model

Have a model decide what code can't check, such as whether an answer is polite.

## How it works
A rubric is a scorer with a name, one criterion and a judge. The judge is any model: it takes a
prompt and returns a reply. The rubric writes the prompt and reads the verdict from the reply.

## Rules
- The judge sees the case's input, its expected value if it has one, the output and the criterion. A
  rubric can hide the expected value.
- The reply's last line is the verdict, PASS or FAIL. Case and punctuation around it don't matter.
- The lines before it are the score's reason, for passes too.
- A pass is worth 1 and a fail 0.
- A judge that returns an error, or whose reply doesn't end with a verdict, is an error and not a
  fail.

## Not obvious
- There is no 1 to 10 scale. Models use one unevenly, and someone has to pick the number that
  passes. Several rubrics with one criterion each say more.
- The reason comes before the verdict, so the model thinks before it decides.
- The input, the expected value and the output are shown in their Rust debug form. That works for
  structs as well as text, and text can't break out of its quotes to pose as part of the prompt. An
  answer can still try to talk the judge round.
- A judge makes mistakes. Compare its verdicts with your own on some cases before relying on it.
