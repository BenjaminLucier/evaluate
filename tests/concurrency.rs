//! Running several cases at once.

mod common;

use std::cell::{Cell, RefCell};
use std::time::Duration;

use common::{block_on, wait};
use evaluate::{Case, Context, Error, Eval, Run, Score, Scorer};

/// Counts how many are in flight, and the most there have been.
#[derive(Default)]
struct InFlight {
    now: Cell<usize>,
    most: Cell<usize>,
}

impl InFlight {
    async fn wait(&self) {
        self.now.set(self.now.get() + 1);
        self.most.set(self.most.get().max(self.now.get()));
        wait(3).await;
        self.now.set(self.now.get() - 1);
    }
}

/// A scorer that has to wait, like a judge.
struct Judge<'a>(&'a InFlight);

impl<I, O, E> Scorer<I, O, E> for Judge<'_> {
    fn name(&self) -> &'static str {
        "judge"
    }

    async fn score(&self, _: Context<'_, I, O, E>) -> Result<Score, Error> {
        self.0.wait().await;
        Ok(Score::pass())
    }
}

/// The most model calls in flight, the subject's and the scorer's together, over 10 runs.
fn most_in_flight(limit: Option<usize>) -> usize {
    let in_flight = InFlight::default();
    let subject = async |(): &()| {
        in_flight.wait().await;
        Ok(())
    };
    let cases = ["a", "b", "c", "d", "e"].map(|id| Case::<()>::new(id, ()));
    let mut eval = Eval::new(cases, subject)
        .scorer(Judge(&in_flight))
        .trials(2);
    if let Some(limit) = limit {
        eval = eval.concurrency(limit);
    }
    let report = block_on(eval.run()).unwrap();
    assert_eq!(report.scorers()[0].n(), 10);
    in_flight.most.get()
}

#[test]
fn runs_happen_one_at_a_time_unless_a_limit_is_set() {
    assert_eq!(most_in_flight(None), 1);
}

#[test]
fn the_limit_is_reached_and_never_passed() {
    assert_eq!(most_in_flight(Some(3)), 3);
}

#[test]
fn a_limit_over_the_number_of_runs_starts_them_all() {
    assert_eq!(most_in_flight(Some(100)), 10);
}

#[test]
fn a_limit_of_0_counts_as_1() {
    assert_eq!(most_in_flight(Some(0)), 1);
}

#[test]
fn a_slow_case_does_not_hold_up_the_rest_or_change_the_order_of_the_report() {
    let finished = RefCell::new(Vec::new());
    let subject = async |input: &(&'static str, usize)| {
        let (id, waits) = *input;
        wait(waits).await;
        finished.borrow_mut().push(id);
        Ok(id)
    };
    let cases = [("slow", 50), ("b", 1), ("c", 1), ("d", 1)]
        .map(|input| Case::<_, &str>::new(input.0, input).with_expected("none of them"));
    let report = block_on(
        Eval::new(cases, subject)
            .scorer(evaluate::ExactMatch)
            .concurrency(2)
            .run(),
    )
    .unwrap();

    assert_eq!(*finished.borrow(), ["b", "c", "d", "slow"]);
    let ids: Vec<_> = report.runs().iter().map(Run::case_id).collect();
    assert_eq!(ids, ["slow", "b", "c", "d"]);
    let outputs: Vec<_> = report
        .runs()
        .iter()
        .map(|run| *run.output().unwrap())
        .collect();
    assert_eq!(outputs, ["slow", "b", "c", "d"]);
    assert_eq!(report.scorers()[0].failing_cases(), ["slow", "b", "c", "d"]);
}

#[test]
fn a_case_whose_trials_overlap_with_another_case_is_listed_once() {
    let subject = async |waits: &usize| {
        wait(*waits).await;
        Ok("wrong")
    };
    let cases = [("a", 5), ("b", 1)].map(|(id, waits)| Case::new(id, waits).with_expected("right"));
    let report = block_on(
        Eval::new(cases, subject)
            .scorer(evaluate::ExactMatch)
            .trials(3)
            .concurrency(4)
            .run(),
    )
    .unwrap();
    assert_eq!(report.scorers()[0].failing_cases(), ["a", "b"]);
    let trials: Vec<_> = report.runs().iter().map(Run::trial).collect();
    assert_eq!(trials, [1, 2, 3, 1, 2, 3]);
}

#[test]
fn run_with_sees_each_scored_run_as_it_finishes() {
    let subject = async |waits: &usize| {
        wait(*waits).await;
        Ok(())
    };
    let cases = [("slow", 50), ("b", 1), ("c", 1)].map(|(id, waits)| Case::<usize>::new(id, waits));
    let mut seen = Vec::new();
    let eval = Eval::new(cases, subject)
        .check("ok", |_| true)
        .concurrency(2);
    let report = block_on(eval.run_with(|run| {
        assert!(run.outcomes()[0].score().unwrap().passed());
        seen.push(run.case_id().to_owned());
    }))
    .unwrap();
    assert_eq!(seen, ["b", "c", "slow"]);
    assert_eq!(report.runs().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn on_tokio_the_waiting_overlaps() {
    let start = tokio::time::Instant::now();
    let cases = (0..10).map(|i| Case::<()>::new(i.to_string(), ()));
    let subject = async |(): &()| {
        tokio::time::sleep(Duration::from_secs(1)).await;
        Ok(())
    };
    let eval = Eval::new(cases, subject)
        .check("ok", |_| true)
        .concurrency(5);
    eval.run().await.unwrap();
    assert_eq!(start.elapsed().as_secs(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_eval_runs_in_a_spawned_tokio_task() {
    let cases = (0..20).map(|i| Case::<u32>::new(i.to_string(), i));
    let subject = async |input: &u32| {
        let input = *input;
        // Finishes on another thread and wakes the eval from there.
        let doubled = tokio::spawn(async move { input * 2 });
        doubled.await.map_err(Error::subject)
    };
    let eval = Eval::new(cases, subject)
        .check("doubled", |run| *run.output == run.case.input * 2)
        .concurrency(4);
    let report = tokio::spawn(eval.run()).await.unwrap().unwrap();
    assert_eq!(report.scorers()[0].n(), 20);
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}
