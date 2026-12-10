# Agents

An agent doesn't just answer: it calls tools, changes things and spends tokens on the way. A good
eval checks those too. A right answer reached by guessing instead of searching is a bug waiting to
happen.

## Return everything you want to check

The subject's output is whatever type you choose. For an agent, make it a struct with the answer
and what the agent did:

```rust,ignore
{{#rustdoc_include ../../examples/agent.rs:types}}
```

The subject runs the agent and fills the struct in from its trace. The expected value can be a
struct too.

## Check each part on its own

Give each part its own scorer, so the report says which part went wrong:

```rust,ignore
{{#rustdoc_include ../../examples/agent.rs:eval}}
```

```text
answer: mean 1.000 (95% CI 0.380-1.000), passed 3/3 (100.0%)
tools: mean 0.333 (95% CI 0.062-0.795), passed 1/3 (33.3%)
  failing:
    percent, trial 1: missing "calculator"
    half, trial 1: the calls were ["calculator", "search"], out of order
tokens: total 1025, mean 341.7, from 95 to 620 (3 runs)
```

Every answer was right, and two of three were reached the wrong way. The agent did a sum in its
head instead of using the calculator, and used a number before searching for it. A single "is the
answer right" score would have hidden both.

When the output's parts each match a whole expected value, `on` is shorter than a check:
`on(|reply: &Reply| &reply.tools, ToolCalls::includes())`. Here the expected value holds both the
answer and the tools, so checks pick out the part each needs and call `compare`.

## `ToolCalls`

`ToolCalls` compares the calls an agent made with the calls a case expects. There are four ways to
match, from strictest to loosest:

| Constructor | Passes when the calls are |
|---|---|
| `ToolCalls::exact()` | exactly the expected ones, in order, nothing else |
| `ToolCalls::any_order()` | exactly the expected ones, in any order |
| `ToolCalls::in_order()` | the expected ones in order, with others allowed in between |
| `ToolCalls::includes()` | the expected ones somewhere, with others allowed |

The reason names the calls that were missing, not expected, or out of order.

Calls are compared with `==`, so a call is whatever type you make it. If it's a tool name, only
names count. If it's a struct with arguments, the arguments count as its `PartialEq` says. To let
an argument take any of several values, or not matter at all, compare with an expected type of
your own; the [recipes](recipes.md#tool-calls-whose-arguments-can-vary) show how. That's how
benchmarks such as BFCL accept several right arguments.

## Check where it ended up

An agent can reach the right result in more ways than a list of calls allows. For agents that
change things, such as booking a room or editing a file, it's often better to check the **state**
it left behind than the path it took. Give each run fresh state, have the subject return it with
the reply, and compare it with what the case expects. The
[recipes](recipes.md#checking-what-an-agent-changed) have a complete example. Benchmarks such as
tau-bench score agents this way.

To require both the state and the calls, with a reason that says which one failed, combine the two
scorers with `all_of`.

## Cost and other numbers

A **metric** is a number for each run that isn't a verdict: tokens, cost, steps, seconds taken.
`metric` takes a name and a closure that reads it from the run:

```rust,ignore
.metric("tokens", |run| f64::from(run.output.tokens))
.metric("cost", |run| run.output.cost_usd)
.metric("steps", |run| run.output.steps.len() as f64)
.metric("seconds", |run| run.duration.as_secs_f64())
```

The report gives the total, mean, lowest and highest. A comparison says whether each went higher
or lower, and whether that's more than chance, but gives no verdict: higher is bad for cost and
good for, say, recall. The closure can return an `Option<f64>` to leave a run out, and runs whose
subject failed have no value.

## Judging the answer

When "right" needs judgement, such as whether the answer is helpful or follows a policy, add a
[rubric](judges.md) on the answer part with `on`.
