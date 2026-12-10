Things people need around an eval that don't need an API of their own. The examples use tokio, but
any runtime works.

# Timeouts and retries

They go in the subject, where you know what is worth retrying. A run that still fails counts as an
error, not as a wrong answer.

```rust
use std::time::Duration;

use evaluate::Error;

async fn ask_model(question: &str) -> Result<String, std::io::Error> {
    // Call your model here.
    Ok(format!("You asked: {question}"))
}

async fn subject(question: &String) -> Result<String, Error> {
    let mut attempt = 1;
    loop {
        let reply = tokio::time::timeout(Duration::from_secs(30), ask_model(question)).await;
        match reply {
            Ok(Ok(reply)) => return Ok(reply),
            _ if attempt < 3 => tokio::time::sleep(Duration::from_secs(attempt)).await,
            Ok(Err(error)) => return Err(Error::subject(error)),
            Err(timeout) => return Err(Error::subject(timeout)),
        }
        attempt += 1;
    }
}
```

The run's duration covers all the attempts.

# Long evals

Log each run as it finishes, and a crash or a closed laptop costs you only the runs in progress.
`Eval::resume` has an example that starts the eval the first time and continues it after that.

# Panics

A panic in a subject ends the whole eval, and results that weren't logged are lost. If yours can
panic, run it in a task of its own, which turns the panic into an error.

```rust
use evaluate::Error;

async fn answer(question: String) -> String {
    question.parse::<u32>().expect("a number").to_string()
}

async fn subject(question: &String) -> Result<String, Error> {
    tokio::spawn(answer(question.clone())).await.map_err(Error::subject)
}
```

# Different checks for different cases

Make the expected value a list of checks. With the `json` feature and serde's `Deserialize`, the
list can come from the dataset.

```rust
use evaluate::{Case, Eval, Score};

#[derive(Debug)]
enum Check {
    Contains(String),
    MaxLen(usize),
}

impl Check {
    fn passes(&self, output: &str) -> bool {
        match self {
            Check::Contains(text) => output.contains(text),
            Check::MaxLen(len) => output.len() <= *len,
        }
    }
}

let cases = [
    Case::new("france", "What is the capital of France?")
        .with_expected(vec![Check::Contains("Paris".into()), Check::MaxLen(100)]),
    Case::new("haiku", "Write a haiku.").with_expected(vec![Check::MaxLen(80)]),
];
let subject = async |_: &&str| Ok("It is Paris.");

let eval = Eval::new(cases, subject).check("checks", |run| {
    let Some(checks) = &run.case.expected else {
        return Score::fail("the case has no checks");
    };
    match checks.iter().find(|check| !check.passes(run.output)) {
        Some(check) => Score::fail(format!("failed {check:?}")),
        None => Score::pass(),
    }
});
```

A `Rubric` in the same eval would show the judge that list as the reference answer. Turn that off
with `Rubric::without_expected`.

# Is the judge any good?

Take a saved report with one trial, label its answers yourself, and score it again with the judge
and a check that passes on your label. Then see how often they agree.

```rust
use evaluate::{Agreement, Case, Error, Eval, Judge, Report, Rubric};

async fn test_judge(
    saved: Report<String>,
    judge: impl Judge,
) -> Result<Option<Agreement>, Error> {
    // The saved report's cases, and whether you find each answer polite.
    let cases = [
        Case::new("late", "Where is my order?").with_expected(true),
        Case::new("refund", "I want my money back.").with_expected(false),
    ];
    let not_called = async |_: &&str| Err(Error::subject("rescoring doesn't call this"));

    let report = Eval::new(cases, not_called)
        .check("human", |run| run.case.expected == Some(true))
        .scorer(Rubric::new("polite", "The answer is polite.", judge).without_expected())
        .rescore(saved)
        .await?;
    Ok(report.agreement("human", "polite"))
}
```

Printing the result shows where the judge went wrong:

```text
polite against human: agreed on 47/50 (94.0%), kappa 0.805
  passed 39/40 good and failed 8/10 bad
  wrongly passed: refund, angry
  wrongly failed: late
```

Don't go by the first percentage alone. When most answers are good, a judge that passes everything
agrees with you most of the time and catches nothing. Include enough bad answers to tell.

# Which version is better?

Run the current version first and make its answers the expected values. Then run the new version
with a `Pairwise` scorer, which asks the judge in both orders which answer is better.

```rust
use evaluate::{Case, Error, Eval, Judge, Pairwise, Report};

async fn current(question: &String) -> Result<String, Error> {
    // Call the version in use here.
    Ok(format!("You asked: {question}"))
}

async fn candidate(question: &String) -> Result<String, Error> {
    // Call the new version here.
    Ok(format!("Thanks for asking: {question}"))
}

async fn side_by_side(
    questions: Vec<Case<String, String>>,
    judge: impl Judge,
) -> Result<Report<String>, Error> {
    let before = Eval::new(questions.clone(), current).run().await?;

    // A case whose answer failed has nothing to compare with, so it is skipped.
    let cases = questions.into_iter().zip(before.runs()).map(|(mut case, run)| {
        case.expected = run.output().ok().cloned();
        case
    });
    let pairwise = Pairwise::new("helpful", "The answer helps the customer.", judge);
    Eval::new(cases, candidate).scorer(pairwise).run().await
}
```

The mean is the new version's win rate, with a tie as half a win. Above 0.5 it is ahead. Whether
that is more than chance shows in its interval: if the whole of it is above 0.5, it is.

# Failing CI when scores drop

Save a good report, commit it, and compare with it. A `Gate` fails on errors and on cases that
weren't compared as well as on a drop, so an outage doesn't pass.

```rust
# #[cfg(feature = "json")]
fn gate(report: &evaluate::Report<String>) -> Result<(), Box<dyn std::error::Error>> {
    use evaluate::{Gate, Report};

    let baseline = Report::<String>::read_json(std::fs::File::open("baseline.json")?)?;
    let comparison = report.compare(&baseline);
    println!("{report:#}\n\n{comparison}");

    // A timeout in 50 runs is fine, and so is a drop of up to 0.02 in any mean, but only if the
    // comparison can show that it is no larger.
    Gate::new().errors(0.02).margin(0.02).check(&comparison)?;
    Ok(())
}
```

Without a margin, the gate fails on a verdict of worse, which small evals rarely reach. With one,
it fails unless the difference's interval stays above minus the margin, which small evals rarely
manage either: pick the margin, then ask `cases_to_detect` how many cases it takes.

After changing a rubric, score the baseline again with `Eval::rescore` before comparing. Otherwise
part of the difference is the rubric's.

Small evals miss real drops. In a simulation of a pass rate that fell by 10 points, 20 cases with
one trial noticed 4% of the time, and 50 cases with 10 trials 92%. To find out how many cases you
need, ask `ScorerComparison::cases_to_detect` after a first comparison, or `cases_to_detect` before
one.
