//! Continuing from earlier runs.

mod common;

use std::cell::{Cell, RefCell};

use common::{block_on, wait};
use evaluate::{Case, Error, Eval, Judge, Report, Rubric, Run};

fn cases(ids: &[&str]) -> Vec<Case<String>> {
    let case = |id: &&str| Case::new(*id, String::from(*id)).with_tag("new");
    ids.iter().map(case).collect()
}

fn id<O>(run: &Run<O>) -> (String, usize) {
    (run.case_id().to_owned(), run.trial())
}

/// Two trials of "a" and "down", where the subject fails on "down".
fn first_report(judge: impl Judge) -> Report<String> {
    let subject = async |input: &String| match input.as_str() {
        "down" => Err(Error::subject("timed out")),
        input => Ok(format!("old {input}")),
    };
    let eval = Eval::new(cases(&["a", "down"]), subject)
        .scorer(Rubric::new("good", "It is good.", judge))
        .trials(2);
    block_on(eval.run()).unwrap()
}

async fn passes(_prompt: &str) -> Result<String, Error> {
    wait(1).await;
    Ok(String::from("PASS"))
}

async fn broken(_prompt: &str) -> Result<String, Error> {
    wait(1).await;
    Err(Error::scorer("rate limited"))
}

#[test]
fn only_missing_and_failed_runs_call_the_subject() {
    let called = RefCell::new(Vec::new());
    let subject = async |input: &String| {
        called.borrow_mut().push(input.clone());
        Ok(format!("new {input}"))
    };
    let judged = Cell::new(0);
    let judge = async |_: &str| {
        judged.set(judged.get() + 1);
        Ok(String::from("FAIL"))
    };
    let mut seen = Vec::new();
    let eval = Eval::new(cases(&["b", "a", "down"]), &subject)
        .scorer(Rubric::new("good", "It is good.", judge))
        .metadata("model", "small")
        .trials(2);
    let earlier = first_report(passes).into_runs();
    let report = block_on(eval.resume(earlier, |run| seen.push(id(run)))).unwrap();

    assert_eq!(*called.borrow(), ["b", "b", "down", "down"]);
    assert_eq!(judged.get(), 4);
    let new = [("b", 1), ("b", 2), ("down", 1), ("down", 2)];
    assert_eq!(seen, new.map(|(id, trial)| (String::from(id), trial)));
    let outputs: Vec<_> = report
        .runs()
        .iter()
        .map(|run| run.output().unwrap())
        .collect();
    assert_eq!(
        outputs,
        ["new b", "new b", "old a", "old a", "new down", "new down"]
    );
    assert_eq!(report.scorers()[0].failing_cases(), ["b", "down"]);
    assert_eq!(report.metadata()["model"], "small");
}

#[test]
fn scorers_that_failed_or_are_new_score_the_kept_outputs() {
    let eval = Eval::new(cases(&["a"]), async |_: &String| -> Result<String, Error> {
        panic!("the subject was called")
    })
    .check("new", |run| run.output == "old a")
    .scorer(Rubric::new("good", "It is good.", passes))
    .trials(2)
    .concurrency(2);
    let mut seen = 0;
    let report = block_on(eval.resume(first_report(broken).into_runs(), |_| seen += 1)).unwrap();
    assert_eq!(seen, 2);
    for scorer in report.scorers() {
        assert_eq!((scorer.n(), scorer.pass_rate()), (2, Some(1.0)));
    }
}

#[test]
fn the_last_run_of_a_trial_counts_and_runs_of_other_cases_are_left_out() {
    let good = first_report(passes).into_runs();
    let bad = first_report(broken).into_runs();
    let eval = Eval::new(cases(&["a"]), async |_: &String| -> Result<String, Error> {
        panic!("the subject was called")
    })
    .scorer(Rubric::new("good", "It is good.", broken));
    let report = block_on(eval.resume(bad.into_iter().chain(good), |_| {
        panic!("nothing was new");
    }))
    .unwrap();
    assert_eq!(report.runs().len(), 1);
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}

#[test]
fn resuming_can_be_spawned_on_a_multithreaded_runtime() {
    fn assert_send<T: Send>(value: T) -> T {
        value
    }
    let subject = async |input: &String| {
        wait(1).await;
        Ok(input.clone())
    };
    let eval = Eval::new(cases(&["a", "down"]), subject)
        .scorer(Rubric::new("good", "It is good.", passes))
        .metric("length", |run| {
            u32::try_from(run.output.len()).ok().map(f64::from)
        })
        .concurrency(2);
    let earlier = first_report(broken).into_runs();
    let report = block_on(assert_send(eval.resume(earlier, |_| {}))).unwrap();
    assert_eq!(report.metrics()[0].total(), 9.0);
}

#[test]
fn a_case_whose_version_changed_is_run_again() {
    let versioned = |versions: &[(&str, Option<&str>)]| -> Vec<Case<String>> {
        let case = |(id, version): &(&str, Option<&str>)| {
            let case = Case::new(*id, String::from(*id));
            match version {
                Some(version) => case.with_version(*version),
                None => case,
            }
        };
        versions.iter().map(case).collect()
    };
    let first = Eval::new(
        versioned(&[
            ("same", Some("1")),
            ("edited", Some("1")),
            ("unversioned", None),
        ]),
        async |input: &String| Ok(format!("old {input}")),
    )
    .scorer(Rubric::new("good", "It is good.", passes));
    let earlier = block_on(first.run()).unwrap().into_runs();

    let called = RefCell::new(Vec::new());
    let subject = async |input: &String| {
        called.borrow_mut().push(input.clone());
        Ok(format!("new {input}"))
    };
    let cases = versioned(&[
        ("same", Some("1")),
        ("edited", Some("2")),
        ("unversioned", Some("1")),
    ]);
    let eval = Eval::new(cases, &subject).scorer(Rubric::new("good", "It is good.", passes));
    let report = block_on(eval.resume(earlier, |_| {})).unwrap();

    assert_eq!(*called.borrow(), ["edited", "unversioned"]);
    let runs: Vec<_> = report
        .runs()
        .iter()
        .map(|run| (run.output().unwrap().as_str(), run.version()))
        .collect();
    assert_eq!(
        runs,
        [
            ("old same", Some("1")),
            ("new edited", Some("2")),
            ("new unversioned", Some("1")),
        ]
    );
}

#[test]
fn rescoring_keeps_the_version_a_run_was_made_from() {
    let case = |version: &str| [Case::<String>::new("a", String::from("a")).with_version(version)];
    let subject = async |input: &String| Ok(input.clone());
    let first = Eval::new(case("1"), subject).scorer(Rubric::new("good", "It is good.", passes));
    let report = block_on(first.run()).unwrap();
    let again = Eval::new(case("2"), subject).scorer(Rubric::new("good", "It is good.", passes));
    let rescored = block_on(again.rescore(report)).unwrap();
    assert_eq!(rescored.runs()[0].version(), Some("1"));
}
