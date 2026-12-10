# Text and meaning

Most LLM output is text, and text can be right in many ways. "Paris", "Paris." and "It's Paris"
are all correct, and a strict comparison fails two of them. This page goes from the strictest
scorers to the loosest.

| Approach | "Paris." vs "paris" | "the meeting moved to Tuesday" vs "it's on Tuesday now" |
|---|---|---|
| `ExactMatch` | fails | fails |
| `normalize` then compare | passes | fails |
| `Similarity` (word overlap) | passes | partial |
| `Semantic` (embeddings) | passes | probably passes |
| `Rubric` (a judge model) | passes | passes, and can explain why |

Stricter is cheaper, faster and fully predictable. Looser understands more but can be fooled.
Pick the strictest that accepts every right answer you've seen.

## Exact and contains

`ExactMatch` compares the output with the expected value as it is: case, punctuation and spacing
all count. `Contains` passes when the expected text appears anywhere in the output, which suits
answers that come with a sentence around them. Case still counts.

Both stay strict on purpose. Every benchmark cleans text up in its own way, so a silent clean-up
would make scores impossible to compare. Clean-up is a function you call, so it shows in the code.

## Clean-up with `normalize`

The `normalize` module has one function per step:

| Function | Does |
|---|---|
| `lowercase` | lowers the case |
| `without_punctuation` | removes ASCII punctuation |
| `without_articles` | removes "a", "an" and "the" as whole words, in lower case only |
| `collapse_whitespace` | turns runs of spaces into one and trims the ends |
| `squad` | all four in the order of the SQuAD benchmark's script |

`normalize::squad` gives exactly what SQuAD's official script gives, so a check using it reproduces
that benchmark's exact match. The [recipes](recipes.md#exact-match-as-squad-scores-it) have the
check, with several accepted answers per case.

Say which clean-up you used when you report a score. The same answers score differently under
each.

## Word overlap with `Similarity`

`Similarity` scores how alike the output is to the expected text, from 0 to 1. It has four
measures:

| Measure | Counts | Good for |
|---|---|---|
| `same_words()` | 1 for the same words in the same order, else 0 | exact answers, ignoring case and punctuation |
| `token_f1()` | words shared in any order, each matched once | short answers, as in SQuAD and similar benchmarks |
| `rouge_l()` | the longest run of words shared in order, as an F1 | summaries and longer text |
| `levenshtein()` | character edits, out of the longer text's length | typos, names, codes |

The word measures split text into lowercased runs of letters and digits, so case, punctuation and
spacing don't count. Levenshtein counts every character.

Only a perfect score passes, unless you lower the bar with `passing_at`:

```rust,ignore
Similarity::token_f1().passing_at(0.8)
```

A close text that passes keeps its reason, so the report shows what differed. Here's how the
measures see two pairs:

```rust,ignore
{{#rustdoc_include ../../examples/scoring.rs:text}}
```

```text
"Paris." vs "paris": equal false, SQuAD equal true, token F1 1.00, ROUGE-L 1.00, Levenshtein 0.67
"The Eiffel Tower" vs "Eiffel Tower": equal false, SQuAD equal true, token F1 0.80, ROUGE-L 0.80, Levenshtein 0.75
```

Word measures don't drop words like "the", which only makes sense in English. Split at anything
that isn't a letter or digit, "don't" becomes "don" and "t".

## Meaning with `Semantic`

Two answers can mean the same with no words in common. An **embedding model** turns a text into a
list of numbers, a vector, such that texts with similar meanings get vectors pointing in similar
directions. `Semantic` embeds the output and the expected text and scores the **cosine
similarity** of the two vectors: 1 for the same direction, 0 for unrelated.

evaluate doesn't include an embedding model. Like a subject or a judge, it's any async function
you write, here from `&str` to `Result<Vec<f32>, Error>`:

```rust,ignore
{{#rustdoc_include ../../examples/semantic.rs:eval}}
```

```text
semantic: mean 0.952 (95% CI 0.602-1.000), passed 6/9 (66.7%)
  failing:
    friday, trial 1: cosine similarity 0.856, below 0.9
    friday, trial 2: cosine similarity 0.856, below 0.9
    friday, trial 3: cosine similarity 0.856, below 0.9
4 calls to the embedding model
```

Things to know:

- **The score is the cosine similarity**, with anything below 0 counted as 0. It passes at the
  threshold you give.
- **There's no default threshold**, because similarity depends on the model. With some models,
  unrelated sentences reach 0.7. Pick one by comparing with your own labels:
  [Testing a judge](judge-testing.md#choosing-a-semantic-threshold) shows how.
- **Each text is embedded once.** `Semantic` keeps every embedding it makes, by text, for as long
  as it lives. Above, nine runs needed four calls: two distinct outputs and two distinct expected
  texts. A failed call isn't kept, so it's tried again next time.
- **Embeddings miss what matters to you.** The `friday` answer says the meeting is on; the
  expected one says it's cancelled. They share most of their words and score 0.856. Real embedding
  models are much better than this stand-in, but negation and numbers are known weak spots. Use a
  rubric when a small difference in wording changes the answer.

Embeddings of different lengths, all zeros, or containing a value that isn't a finite number are
an error, not a fail. `cosine(a, b)` is public, for checks that compare embeddings themselves, and
`Semantic::compare` scores two texts directly with the same cache.

## A judge model

When the question is whether the answer is right, polite, or faithful to a source, a judge model
is the loosest and the most capable: [A model as judge](judges.md).
