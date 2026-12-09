//! Scoring a report's outputs again.

mod common;

use common::{block_on, wait};
use evaluate::{Case, Error, Eval, Judge, Report, Rubric, Run, ScorerReport, Subject};

/// A model that must not be called.
struct Off;

impl Subject<String> for Off {
    type Output = String;

    async fn run(&self, _input: &String) -> Result<String, Error> {
        wait(0).await;
        panic!("the subject was called");
    }
}

fn cases<const N: usize>(ids: [&str; N]) -> [Case<String>; N] {
    ids.map(|id| Case::new(id, id.to_owned()))
}

/// Two trials of "fine" and "down", where the subject always fails on "down".
fn first_report(judge: impl Judge) -> Report<String> {
    let subject = async |input: &String| match input.as_str() {
        "down" => Err(Error::subject("timed out")),
        input => Ok(format!("{input} answer")),
    };
    let eval = Eval::new(cases(["fine", "down"]), subject)
        .scorer(Rubric::new("good", "It is good.", judge))
        .metadata("model", "small")
        .trials(2);
    block_on(eval.run()).unwrap()
}

async fn broken(_prompt: &str) -> Result<String, Error> {
    wait(1).await;
    Err(Error::scorer("rate limited"))
}

#[test]
fn rescoring_replaces_the_scores_and_never_calls_the_subject() {
    let before = first_report(broken);
    assert_eq!(before.scorers()[0].errors().len(), 4);

    let eval = Eval::new(cases(["fine", "down"]), Off)
        .check("answers", |run| run.output == "fine answer")
        .check("second_trial", |run| run.trial == 2)
        .concurrency(3);
    let after = block_on(eval.rescore(before.clone())).unwrap();

    let names: Vec<_> = after.scorers().iter().map(ScorerReport::name).collect();
    assert_eq!(names, ["answers", "second_trial"]);
    for (scorer, rate) in after.scorers().iter().zip([1.0, 0.5]) {
        assert_eq!(scorer.n(), 2);
        assert_eq!(scorer.pass_rate(), Some(rate));
        assert_eq!(scorer.errored_cases(), ["down"]);
        assert_eq!(scorer.errors()[0].error(), "the subject failed: timed out");
    }
    let kept = |report: &Report<String>| -> Vec<_> {
        let run = |run: &Run<String>| {
            let output = run.output().cloned().map_err(str::to_owned);
            (
                run.case_id().to_owned(),
                run.trial(),
                run.duration(),
                output,
            )
        };
        report.runs().iter().map(run).collect()
    };
    assert_eq!(kept(&after), kept(&before));
}

#[test]
fn a_case_can_get_another_expected_value() {
    let case = Case::new("fine", String::from("fine")).with_expected("fine answer");
    let down = Case::new("down", String::from("down"));
    let eval = Eval::new([case, down], Off).scorer(evaluate::ExactMatch);
    let report = block_on(eval.rescore(first_report(broken))).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}

#[test]
fn the_metadata_of_the_outputs_is_kept() {
    let eval = Eval::new(cases(["fine", "down"]), Off).metadata("model", "large");
    let mut report = block_on(eval.rescore(first_report(broken))).unwrap();
    assert_eq!(report.metadata()["model"], "small");
    report.set_metadata("judge", "v2");
    assert_eq!(report.metadata()["judge"], "v2");
}

#[test]
fn the_eval_and_the_report_need_the_same_cases() {
    let rescore = |ids: &[&str]| {
        let cases = ids.iter().map(|id| Case::<String>::new(*id, String::new()));
        let eval = Eval::new(cases, Off).check("unused", |_| -> bool { panic!("it was scored") });
        block_on(eval.rescore(first_report(broken)))
    };
    for (ids, odd_one) in [(&["fine"][..], "down"), (&["fine", "down", "new"], "new")] {
        let result = rescore(ids);
        assert!(matches!(result, Err(Error::CaseMismatch(id)) if id == odd_one));
    }
    let twice = rescore(&["fine", "fine", "down"]);
    assert!(matches!(twice, Err(Error::DuplicateCaseId(_))));
}

#[test]
fn rescoring_can_be_spawned_on_a_multithreaded_runtime() {
    fn assert_send<T: Send + 'static>(value: T) -> T {
        value
    }
    let judge = async |_: &str| {
        wait(1).await;
        Ok(String::from("PASS"))
    };
    let eval = Eval::new(cases(["fine", "down"]), Off)
        .scorer(Rubric::new("good", "It is good.", judge))
        .concurrency(2);
    let report = block_on(assert_send(eval.rescore(first_report(broken)))).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}
