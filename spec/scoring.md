---
code: [src/score.rs, src/scorer.rs, src/scorers.rs, src/adapters.rs, src/context.rs, src/lists.rs,
  src/valid_json.rs, src/text.rs, src/combine.rs, src/normalize.rs, src/semantic.rs]
tests: [tests/scorers.rs, tests/adapters.rs, tests/lists.rs, tests/json.rs, tests/text.rs,
  tests/combine.rs, tests/normalize.rs, tests/semantic.rs]
---
# Scoring

Each scorer judges every output on its own.

## How it works
A score is a value from 0 to 1, a pass or a fail, and an optional reason. The scorer decides what
passes, so 0.7 can pass one scorer and fail another. A scorer sees the whole case, the output,
how long the subject took and which trial it was.

A check is a scorer made from a closure. Three functions change a scorer you already have: `on` has
it judge one part of the output, `named` gives it another name and `when` limits it to some cases.
`all_of` and `at_least` make one scorer of several, which passes when all of them or at least k
pass.

## Rules
- A score that is NaN or outside 0 to 1 can't be made.
- `ExactMatch` passes when the output equals the expected value.
- `Contains` passes when the output contains the expected text. Upper and lower case differ.
- `Within` passes a number within an absolute tolerance of the expected one, a share of it, or
  either. NaN fails.
- `Overlap` scores a list by the items it shares with the expected list: precision, recall or F1.
  Items are matched one to one and order doesn't matter. Only a perfect score passes unless the
  threshold is lowered.
- `Similarity` scores text by how alike it is to the expected text. Four measures compare words,
  lowercased runs of letters and digits, so case, punctuation and spacing don't count:
  - same words: 1 for the same words in the same order, otherwise 0;
  - token F1: the words shared in any order, each matched at most once;
  - ROUGE-L: the longest run of words shared in order, as an F1.

  The fourth, Levenshtein, counts the character edits from the output to the expected text, out of
  the longer one's length, with case and spacing counting. Two texts without words, or two empty
  ones for Levenshtein, score 1. Only a perfect score passes unless the threshold is lowered.
- `ToolCalls` checks the calls an agent made against the expected calls: exactly, in any order, in
  order with others allowed in between, or including the expected ones with others allowed. The
  reason names the calls that were missing, not expected or out of order.
- `ValidJson` passes output that parses as a given type, or as any JSON. It needs the `json`
  feature.
- All of them fail a case that has no expected value, except `ValidJson`, which doesn't use it.
- `Overlap`, `ToolCalls`, `Retrieval` and `Similarity` can also compare two values directly, for a
  check whose expected value holds them along with other things.
- A check returns true or false, worth 1 or 0, or a whole score.
- `on` and `when` keep the scorer's name. All three keep skipping the cases it skips.
- A scorer can say which cases it applies to, and `when` does that for an existing scorer. Runs of
  the other cases are skipped, also when the subject returned an error.
- A scorer that can't reach a verdict returns an error. Other scorers still judge the output.
- `Semantic` scores text by the cosine similarity of its embedding and the expected text's, from a
  model you supply as an async function. The value is the similarity with anything below 0 counted
  as 0, and it passes at the threshold it is given.
- `Semantic` keeps every embedding it makes, by text, for as long as it lives, so each text is
  embedded once across cases and trials. A failed embedding isn't kept.
- Embeddings of different lengths, all zeros or with a value that isn't finite are an error, and
  so is a model that returns none.
- `ExactMatch` and `Contains` compare text as it is. The `normalize` functions lower the case,
  remove ASCII punctuation, remove the articles "a", "an" and "the" as whole words, and collapse
  spaces, each on its own. `squad` does all four in SQuAD's order and gives what its script gives.
- `all_of` and `at_least` take a tuple of up to 8 scorers, or a `Vec` of one type. Parts that don't
  apply to a case are left out, and the whole applies when any part does.
- The combined score is the k-th highest of the parts' scores: the lowest for `all_of`, which needs
  every part that applies. With fewer than k parts that apply, `at_least` fails with a score of 0.
- A combined reason has a line for each part that failed, with its name and reason. `at_least`
  starts with how many passed and how many were needed, and keeps the lines when it passes.
- An error in any part is an error for the whole, naming the part. The parts run one after another.

## Not obvious
- An out-of-range value is an error, not clamped. A judge that answers 7 out of 10 would otherwise
  turn into a perfect score.
- A missing expected value fails instead of being skipped, so a gap in the data shows up. Skipping
  has to be asked for.
- A scorer decides whether it applies from the case alone. It can't skip an output it doesn't like.
- An agent returns the tools it called as part of its output. `on` lets `ToolCalls` judge just the
  calls and the other scorers just the answer. A call is whatever type you make it, so whether the
  arguments count is up to its `PartialEq`. Comparing with an expected type of your own lets an
  argument take any of several values, or none matter; the recipes show it. There is no matcher
  type until users ask for one.
- The state an agent left behind is checked like any output: the subject returns it.
- A scorer reads the case's whole expected value, so a case can't hold an expected answer for
  `Contains` and expected calls for `ToolCalls` at once. Then a check calls `compare` with the part
  it needs.
- Words are split at anything that isn't a letter or digit, so "don't" is "don" and "t". The
  word measures don't drop words like "the" or "a", which only make sense in English.
- `Similarity` keeps the reason when a close text passes, so a report shows what differed.
- `Semantic` has no default threshold, because cosine similarity depends on the model: with some,
  unrelated sentences reach 0.7. Agreement with your own labels picks one; the recipes show how.
- The cache has no limit. An eval holds one embedding per distinct text, which is small next to the
  outputs it keeps anyway.
- Two runs that need a text at the same moment can both ask the model for it. Waiting for the
  first would need a runtime's tools, and costs at most one call per text per run in flight.
- Exact match stays strict by default, because every benchmark normalises differently, and a
  silent clean-up would make scores impossible to compare. The clean-up is a function you call, so
  it shows in the code.
- Only ASCII punctuation goes, as in SQuAD's script, so "«sea»" keeps its quotes.
- The scorer decides what passes, not the report. A new bar is a new scorer: `Eval::rescore` applies
  it to saved outputs without running the subject again. Deciding afterwards, as some libraries do,
  would let the bar move after the results are in.
- A scorer returns one score. Judges that rate several things in one call would save calls, but it
  would change the `Scorer` trait, so it waits for a breaking release and for users to ask. Until
  then, one judge per criterion, or a check that reads a shared verdict.
- Combining keeps each part's reason. Taking the product of the parts' scores, as some harnesses
  do, says that something failed but not what.
- Combined parts aren't in the report on their own. To see each part's pass rate too, add them as
  scorers as well.
- There is no regular expression scorer, since it would add a dependency for what a check does in
  one line.
- Scorers are fixed when the code is compiled. To choose one while it runs, write an enum that
  implements `Scorer`.
