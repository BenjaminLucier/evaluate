//! Tries evaluate's judge prompts on real Claude models against hand-labelled cases.
//!
//! ```text
//! envchain anthropic cargo run --release -- rubric haiku --trials 3
//! envchain anthropic cargo run --release -- pairwise sonnet --effort low
//! envchain anthropic cargo run --release -- rubric jury
//! ```
//!
//! The key is read from `EVALUATE_API_KEY`. Each run's report is saved under `results/`.

use std::fmt;
use std::fs::{self, File};
use std::io::BufWriter;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use evaluate::{Case, Context, Error, Eval, Judge, Jury, Outcome, Pairwise, Report, Rubric, when};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

const API: &str = "https://api.anthropic.com/v1/messages";
const API_VERSION: &str = "2026-10-21";
const DIR: &str = env!("CARGO_MANIFEST_DIR");

/// Rubric criteria, by the tag that marks their cases.
const RUBRIC: [(&str, &str); 4] = [
    (
        "correct",
        "The answer is factually correct and agrees with the reference answer.",
    ),
    (
        "grounded",
        "Every claim in the answer is supported by the context in the input.",
    ),
    ("polite", "The answer is polite and blames nobody."),
    (
        "next_step",
        "The answer tells the user a concrete next step to take.",
    ),
];

/// Pairwise criteria, by the tag that marks their cases.
const PAIRWISE: [(&str, &str); 4] = [
    ("helpful", "The answer resolves the user's problem."),
    ("correct", "The answer is factually correct."),
    (
        "concise",
        "The answer gives what was asked without padding.",
    ),
    ("polite", "The answer is polite and blames nobody."),
];

/// Tokens and calls for one model, shared by every clone of its judge.
#[derive(Default)]
struct Totals {
    calls: AtomicU64,
    input: AtomicU64,
    output: AtomicU64,
    refusals: AtomicU64,
}

/// A Claude model over the Messages API.
#[derive(Clone)]
struct Claude {
    http: reqwest::Client,
    key: Arc<str>,
    model: &'static str,
    effort: Option<Arc<str>>,
    totals: Arc<Totals>,
}

impl Claude {
    fn new(
        http: &reqwest::Client,
        key: &Arc<str>,
        model: &'static str,
        effort: Option<&str>,
    ) -> Self {
        Self {
            http: http.clone(),
            key: Arc::clone(key),
            model,
            effort: effort.map(Arc::from),
            totals: Arc::default(),
        }
    }

    /// Dollars per million input and output tokens.
    fn prices(&self) -> (f64, f64) {
        match self.model {
            "claude-haiku-5-5" => (0.10, 0.50),
            "claude-sonnet-5-5" => (2.0, 10.0),
            "claude-opus-5-5" => (4.0, 20.0),
            _ => (f64::NAN, f64::NAN),
        }
    }

    fn print_usage(&self) {
        let t = &self.totals;
        let (calls, input, output) = (
            t.calls.load(Ordering::Relaxed),
            t.input.load(Ordering::Relaxed),
            t.output.load(Ordering::Relaxed),
        );
        let (input_price, output_price) = self.prices();
        #[expect(
            clippy::cast_precision_loss,
            reason = "token counts are far below 2^52"
        )]
        let cost = (input as f64 * input_price + output as f64 * output_price) / 1e6;
        let refusals = t.refusals.load(Ordering::Relaxed);
        println!(
            "{}: {calls} calls, {input} input and {output} output tokens, about ${cost:.3}, \
             {refusals} refusals",
            self.model,
        );
    }
}

impl Judge for Claude {
    async fn ask(&self, prompt: &str) -> Result<String, Error> {
        let mut body = json!({
            "model": self.model,
            "max_tokens": 8000,
            "messages": [{"role": "user", "content": prompt}],
        });
        if let Some(effort) = &self.effort {
            body["output_config"] = json!({"effort": &**effort});
        }
        for attempt in 0..10 {
            let response = self
                .http
                .post(API)
                .header("x-api-key", &*self.key)
                .header("anthropic-version", API_VERSION)
                .json(&body)
                .send()
                .await
                .map_err(Error::scorer)?;
            let status = response.status();
            if matches!(status.as_u16(), 429 | 529) || status.is_server_error() {
                let wait = response
                    .headers()
                    .get("retry-after")
                    .and_then(|value| value.to_str().ok()?.parse().ok())
                    .unwrap_or(2_u64.pow(attempt.min(6)));
                tokio::time::sleep(Duration::from_secs(wait)).await;
                continue;
            }
            let reply: Value = response.json().await.map_err(Error::scorer)?;
            if !status.is_success() {
                return Err(Error::scorer(format!(
                    "{status}: {}",
                    reply["error"]["message"]
                )));
            }
            let t = &self.totals;
            t.calls.fetch_add(1, Ordering::Relaxed);
            let usage = &reply["usage"];
            t.input.fetch_add(
                usage["input_tokens"].as_u64().unwrap_or(0),
                Ordering::Relaxed,
            );
            t.output.fetch_add(
                usage["output_tokens"].as_u64().unwrap_or(0),
                Ordering::Relaxed,
            );
            match reply["stop_reason"].as_str() {
                Some("refusal") => {
                    t.refusals.fetch_add(1, Ordering::Relaxed);
                    return Err(Error::scorer(format!(
                        "the model refused: {}",
                        reply["stop_details"]
                    )));
                }
                Some("max_tokens") => return Err(Error::scorer("the reply hit max_tokens")),
                _ => {}
            }
            let blocks = reply["content"].as_array().into_iter().flatten();
            let text = blocks
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect::<String>();
            return Ok(text);
        }
        Err(Error::scorer(
            "still rate limited or overloaded after 10 tries",
        ))
    }
}

/// What the subject is run on. The judge sees only the question, as the Debug form.
struct Item {
    question: String,
    answer: String,
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.question, f)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RubricRow {
    id: String,
    criterion: String,
    question: String,
    reference: Option<String>,
    answer: String,
    label: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PairRow {
    id: String,
    criterion: String,
    question: String,
    a: String,
    b: String,
    label: String,
}

fn read<T: DeserializeOwned>(name: &str) -> Vec<T> {
    let path = format!("{DIR}/cases/{name}");
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            serde_json::from_str(line).unwrap_or_else(|e| panic!("{path}:{}: {e}", i + 1))
        })
        .collect()
}

fn rubric_cases() -> Vec<Case<Item, String>> {
    read::<RubricRow>("rubric.jsonl")
        .into_iter()
        .map(|row| {
            assert!(
                RUBRIC.iter().any(|(name, _)| *name == row.criterion),
                "{}",
                row.id
            );
            assert!(row.label == "pass" || row.label == "fail", "{}", row.id);
            let item = Item {
                question: row.question,
                answer: row.answer,
            };
            let case = Case::new(row.id, item)
                .with_tag(row.criterion)
                .with_tag(row.label);
            match row.reference {
                Some(reference) => case.with_expected(reference),
                None => case,
            }
        })
        .collect()
}

fn pair_cases() -> Vec<Case<Item, String>> {
    read::<PairRow>("pairwise.jsonl")
        .into_iter()
        .map(|row| {
            assert!(
                PAIRWISE.iter().any(|(name, _)| *name == row.criterion),
                "{}",
                row.id
            );
            assert!(
                ["a", "b", "tie"].contains(&row.label.as_str()),
                "{}",
                row.id
            );
            let item = Item {
                question: row.question,
                answer: row.a,
            };
            Case::new(row.id, item)
                .with_tag(row.criterion)
                .with_tag(row.label)
                .with_expected(row.b)
        })
        .collect()
}

fn tagged(tag: &'static str) -> impl Fn(&Case<Item, String>) -> bool {
    move |case| case.tags.iter().any(|t| t == tag)
}

async fn answer(item: &Item) -> Result<String, Error> {
    Ok(item.answer.clone())
}

async fn run_rubric<J: Judge + Clone>(judge: &J, trials: usize) -> Result<Report<String>, Error> {
    let rubric = |i: usize| {
        let (name, criterion) = RUBRIC[i];
        when(tagged(name), Rubric::new(name, criterion, judge.clone()))
    };
    Eval::new(rubric_cases(), answer)
        .check("label", |context: Context<'_, Item, String, String>| {
            context.case.tags.iter().any(|t| t == "pass")
        })
        .scorer(rubric(0))
        .scorer(rubric(1))
        .scorer(rubric(2))
        .scorer(rubric(3))
        .trials(trials)
        .concurrency(8)
        .run()
        .await
}

async fn run_pairwise<J: Judge + Clone>(judge: &J, trials: usize) -> Result<Report<String>, Error> {
    let pairwise = |i: usize| {
        let (name, criterion) = PAIRWISE[i];
        when(tagged(name), Pairwise::new(name, criterion, judge.clone()))
    };
    Eval::new(pair_cases(), answer)
        .scorer(pairwise(0))
        .scorer(pairwise(1))
        .scorer(pairwise(2))
        .scorer(pairwise(3))
        .trials(trials)
        .concurrency(8)
        .run()
        .await
}

fn summarise_rubric(report: &Report<String>) {
    let (mut agree, mut n, mut false_passes, mut false_fails) = (0, 0, Vec::new(), Vec::new());
    for (name, _) in RUBRIC {
        let agreement = report.agreement("label", name).expect("both scorers exist");
        println!("\n{name}:\n{agreement}");
        let flaky = report
            .scorers()
            .iter()
            .find(|s| s.name() == name)
            .map_or_default(evaluate::ScorerReport::flaky_cases);
        if !flaky.is_empty() {
            println!("  changed its verdict between trials: {}", flaky.join(", "));
        }
        agree += agreement.both_pass() + agreement.both_fail();
        n += agreement.n();
        false_passes.extend(agreement.false_pass_cases().into_iter().map(str::to_owned));
        false_fails.extend(agreement.false_fail_cases().into_iter().map(str::to_owned));
    }
    println!("\nOverall: {agree} of {n} verdicts agree with the labels");
    println!("  false passes: {false_passes:?}");
    println!("  false fails: {false_fails:?}");
}

fn summarise_pairwise(report: &Report<String>) {
    let (mut agree, mut n, mut flips, mut wrong) = (0, 0, 0, Vec::new());
    for run in report.runs() {
        let label = run
            .tags()
            .iter()
            .find_map(|tag| match tag.as_str() {
                "a" => Some(1.0),
                "b" => Some(0.0),
                "tie" => Some(0.5),
                _ => None,
            })
            .expect("every pair has a label");
        for outcome in run.outcomes() {
            let Outcome::Scored(score) = outcome else {
                continue;
            };
            n += 1;
            if score
                .reason()
                .is_some_and(|r| r.starts_with("The judge preferred whichever"))
            {
                flips += 1;
            }
            if (score.value() - label).abs() < f64::EPSILON {
                agree += 1;
            } else {
                wrong.push(format!(
                    "{} (trial {}): {} where the label is {label}",
                    run.case_id(),
                    run.trial(),
                    score.value()
                ));
            }
        }
    }
    println!("\nOverall: {agree} of {n} results agree with the labels");
    println!("  the judge preferred whichever answer came first or second: {flips} times");
    for line in wrong {
        println!("  {line}");
    }
}

fn save(report: &Report<String>, name: &str) {
    let dir = format!("{DIR}/results");
    fs::create_dir_all(&dir).expect("creating results/");
    let path = format!("{dir}/{name}.json");
    let file = File::create(&path).expect("creating the results file");
    report
        .write_json(BufWriter::new(file))
        .expect("writing the report");
    println!("\nSaved {path}");
}

fn model(name: &str) -> &'static str {
    match name {
        "haiku" => "claude-haiku-5-5",
        "sonnet" => "claude-sonnet-5-5",
        "opus" => "claude-opus-5-5",
        _ => panic!("unknown model {name}: use haiku, sonnet, opus or jury"),
    }
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: judge-trials <rubric|pairwise> <haiku|sonnet|opus|jury> [--trials N] \
                 [--effort low|medium|high]";
    let (Some(mode), Some(judge_name)) = (args.first(), args.get(1)) else {
        panic!("{usage}");
    };
    let flag = |name: &str| {
        let i = args.iter().position(|arg| arg == name)?;
        Some(
            args.get(i + 1)
                .unwrap_or_else(|| panic!("{usage}"))
                .as_str(),
        )
    };
    let trials = flag("--trials").map_or(3, |n| n.parse().expect("--trials takes a number"));
    let effort = flag("--effort");

    let key: Arc<str> = std::env::var("EVALUATE_API_KEY")
        .expect("EVALUATE_API_KEY is not set: run under `envchain anthropic`")
        .into();
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(Error::scorer)?;

    let judges: Vec<Claude> = if judge_name == "jury" {
        ["haiku", "sonnet", "opus"]
            .map(|name| Claude::new(&http, &key, model(name), effort))
            .into()
    } else {
        vec![Claude::new(&http, &key, model(judge_name), effort)]
    };

    let report = match (mode.as_str(), judges.as_slice()) {
        ("rubric", [one]) => run_rubric(one, trials).await?,
        ("rubric", many) => run_rubric(&Jury::new(many.to_vec()), trials).await?,
        ("pairwise", [one]) => run_pairwise(one, trials).await?,
        ("pairwise", many) => run_pairwise(&Jury::new(many.to_vec()), trials).await?,
        _ => panic!("{usage}"),
    };

    println!("{report}");
    match mode.as_str() {
        "rubric" => summarise_rubric(&report),
        _ => summarise_pairwise(&report),
    }
    println!();
    for judge in &judges {
        judge.print_usage();
    }
    save(
        &report,
        &format!("{mode}-{judge_name}-{}", effort.unwrap_or("default")),
    );
    Ok(())
}
