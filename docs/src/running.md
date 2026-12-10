# Running the subject

The **subject** is whatever turns an input into an output: a prompt, a chain of calls, an agent
with tools. evaluate doesn't know or care which model you use. It awaits your code.

## What can be a subject

Any async closure or function that takes `&I` and returns `Result<O, Error>`:

```rust,ignore
// An async function.
async fn ask(question: &String) -> Result<String, Error> {
    let reply = my_client.complete(question).await.map_err(Error::subject)?;
    Ok(reply.text)
}

// An async closure, which can borrow from around it.
let ask = async |question: &String| {
    client.complete(question).await.map(|reply| reply.text).map_err(Error::subject)
};
```

For a subject with state of its own, such as a client and a system prompt, implement `Subject`:

```rust,ignore
use evaluate::{Error, Subject};

struct Assistant {
    client: Client,
    system_prompt: String,
}

impl Subject<String> for Assistant {
    type Output = String;

    async fn run(&self, question: &String) -> Result<String, Error> {
        self.client.chat(&self.system_prompt, question).await.map_err(Error::subject)
    }
}
```

The output type is whatever the subject returns. For an agent, return a struct with the answer
and everything you want to check about how it got there. See [Agents](agents.md).

## Errors aren't wrong answers

When the subject returns an error, the run isn't scored. It counts as an error for every scorer,
and the eval carries on with the other runs. Errors are listed on their own in the report and left
out of the mean and the pass rate.

That's deliberate. A timeout says nothing about whether your prompt is good. If errors counted as
failures, an afternoon of rate limits would look like a regression. The other side is that a report
with one pass and nine timeouts has a 100% pass rate, so always look at the error count too.
[Gates for CI](ci.md) fail on errors by default.

`Error::subject` wraps any error type, or a message:

```rust,ignore
Err(Error::subject("the model refused"))
Err(Error::subject(io_error))
```

The eval itself returns an error only before anything runs: two cases with one id, or two scorers
or metrics with one name.

## Trials

Models give different answers to the same input, so one run per case can mislead. `trials` runs
each case several times:

```rust,ignore
Eval::new(cases, subject).scorer(Contains).trials(5)
```

Each case's mean is the average of its trials, and the report's mean is the average over cases.
With several trials the report also lists **flaky** cases, which passed some trials and failed
others, and gives pass^k and pass@k: how likely k tries are to all pass, or to pass at least once.
See [Reports](reports.md#reliability).

More trials make each case's mean more precise, but they don't replace cases. The interval is
about how the subject would do on other cases like these, and trials of one case say little about
another.

## Concurrency

Runs go one at a time by default, because providers limit how fast you can call them.
`concurrency` sets how many can be in progress at once:

```rust,ignore
Eval::new(cases, subject).scorer(judge).trials(3).concurrency(8)
```

A run holds its place until its last scorer is done, so a judge model's calls count too. A slow
run doesn't hold up later ones while there's room under the limit. The report still lists runs in
case and trial order, however they finished.

All runs share one task: nothing is spawned. So the subject needs no `Send` or `'static` bounds and
can borrow from the function around it, and the eval works on any runtime. Time spent waiting on
models overlaps; time spent computing doesn't. If your subject does heavy work of its own, spawn it
on your runtime inside the subject.

## Progress, and logging as you go

`run_with` takes a callback that sees each run as soon as it has been scored:

```rust,ignore
let mut done = 0;
let report = Eval::new(cases, subject)
    .scorer(Contains)
    .run_with(|run| {
        done += 1;
        eprintln!("{done} done: {} took {:?}", run.case_id(), run.duration());
    })
    .await?;
```

With the `json` feature, the same callback can append each run to a log file, so an interrupted
eval can pick up where it stopped. See [Saving, resuming and scoring again](saving.md).

## Metadata

Note what made the results, such as the model and the prompt version:

```rust,ignore
Eval::new(cases, subject)
    .metadata("model", "claude-sonnet-5-5")
    .metadata("prompt", "v7")
```

The report keeps it, a saved report saves it, and a comparison lists every key that differs
between two reports. That makes it easy to see that two results came from different models.

## Timeouts, retries and panics

These are up to your subject, because only it knows what's worth retrying and they need a timer
from your runtime. The [recipes](recipes.md) show each:

- **Timeouts and retries**: wrap the call in your runtime's timeout and loop. A run that still
  fails is an error, not a wrong answer.
- **Panics**: a panic in the subject ends the whole eval. If yours can panic, run it in a task of
  its own, which turns the panic into an error.
