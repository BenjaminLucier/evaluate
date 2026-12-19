---
code: [src/judge.rs, src/jury.rs]
tests: [tests/judge.rs, tests/jury.rs]
---
# Judging with a model

Have a model decide what code can't check, such as whether an answer is polite.

## How it works
A rubric is a scorer with a name, one criterion and a judge. The judge is any model: it takes a
prompt and returns a reply. The rubric writes the prompt and reads the verdict from the reply.

## Rules
- The judge sees the case's input, its expected value if it has one, the output and the criterion. A
  rubric can hide the expected value.
- A rubric can be given a closure that writes what the judge sees of the case and the output
  instead. That text is set between `<material>` tags, and a closing tag inside it is changed so
  it can't close them early.
- The reply's last line is the verdict, PASS or FAIL. Case and punctuation around it don't matter,
  and neither does a label that ends in a colon before it.
- The lines before it are the score's reason, for passes too.
- A pass is worth 1 and a fail 0.
- A judge that returns an error, or whose reply doesn't end with a verdict, is an error and not a
  fail.

- A jury is a judge made of several judges. It asks them all at once and replies with the verdict
  that more than half of them gave, after how many agreed and their reasons.
- Verdicts are compared without case, a label or the punctuation around them.
- Without a majority the jury returns an error. A judge that fails counts as a vote for nothing.

## Not obvious
- There is no 1 to 10 scale. Models use one unevenly, and someone has to pick the number that
  passes. Several rubrics with one criterion each say more.
- The reason comes before the verdict, so the model thinks before it decides.
- The input, the expected value and the output are shown in their Rust debug form by default. That
  works for structs as well as text, and text can't break out of its quotes to pose as part of the
  prompt. An answer can still try to talk the judge round. Long text is hard to read that way, one
  line of escapes, which is what showing it through a closure is for.
- The verdict is what follows the last colon, so `PASS or FAIL: FAIL` is a fail while `PASS or
  FAIL` is still no verdict.
- A judge makes mistakes. Compare its verdicts with your own on some cases before relying on it.
- A jury makes fewer mistakes than one judge when its judges make different ones, so different
  models help more than asking one model again. An odd number avoids ties.
- A jury works with any rubric or comparison because it votes on the last line of the replies, not
  on PASS or FAIL.
