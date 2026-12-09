//! Scorers made from closures and from other scorers.

mod common;

use common::{block_on, wait};
use evaluate::{
    Case, Contains, Error, Eval, ExactMatch, Outcome, Rubric, Score, ScorerReport, named, on, when,
};

/// What an agent might return.
#[derive(Debug)]
struct Reply {
    text: String,
    tools: Vec<String>,
}

/// Answers "It is Paris." after calling two tools.
async fn agent(_question: &String) -> Result<Reply, Error> {
    wait(1).await;
    Ok(Reply {
        text: String::from("It is Paris."),
        tools: vec![String::from("search"), String::from("read")],
    })
}

fn case(expected: &'static str) -> Case<String, &'static str> {
    Case::new(expected, String::from("Capital of France?")).with_expected(expected)
}

fn tools(reply: &Reply) -> &Vec<String> {
    &reply.tools
}

#[test]
fn on_judges_only_that_part_of_the_output() {
    let eval = Eval::new([case("Paris"), case("search")], agent);
    let report = block_on(eval.scorer(on(|r: &Reply| &r.text, Contains)).run()).unwrap();
    let contains = &report.scorers()[0];
    assert_eq!(contains.name(), "contains");
    assert_eq!(contains.failing_cases(), ["search"]);
}

#[test]
fn on_takes_a_part_of_any_type() {
    let expected = vec![String::from("search"), String::from("read")];
    let case = Case::new("a", String::from("Capital of France?")).with_expected(expected);
    let report = block_on(Eval::new([case], agent).scorer(on(tools, ExactMatch)).run()).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
}

#[test]
fn a_judge_sees_only_that_part_of_the_output() {
    let judge = async |prompt: &str| {
        let verdict = if prompt.contains("It is Paris.") && !prompt.contains("search") {
            "PASS"
        } else {
            "FAIL"
        };
        Ok(String::from(verdict))
    };
    let rubric = Rubric::new("right", "It names the capital.", judge);
    let eval = Eval::new([case("Paris")], agent).scorer(on(|r: &Reply| &r.text, rubric));
    assert_eq!(
        block_on(eval.run()).unwrap().scorers()[0].pass_rate(),
        Some(1.0)
    );
}

#[test]
fn the_same_scorer_can_judge_twice_under_two_names() {
    let eval = Eval::new([case("Paris")], agent)
        .scorer(named("in_text", on(|r: &Reply| &r.text, Contains)))
        .scorer(named("in_tool", on(|r: &Reply| &r.tools[0], Contains)));
    let report = block_on(eval.run()).unwrap();
    let names: Vec<_> = report.scorers().iter().map(ScorerReport::name).collect();
    assert_eq!(names, ["in_text", "in_tool"]);
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
    assert_eq!(report.scorers()[1].pass_rate(), Some(0.0));
}

#[test]
fn adapters_keep_skipping_what_the_scorer_inside_skips() {
    let never = || when(|_| false, Contains);
    let eval = Eval::new([case("Paris")], agent)
        .scorer(named("renamed", on(|r: &Reply| &r.text, never())))
        .scorer(when(|_| true, on(|r: &Reply| &r.text, never())));
    let report = block_on(eval.run()).unwrap();
    assert_eq!(
        report.runs()[0].outcomes(),
        [Outcome::Skipped, Outcome::Skipped]
    );
}

#[test]
fn a_check_returns_a_verdict_or_a_whole_score() {
    let eval = Eval::new([case("Paris")], agent)
        .check("searched", |run| {
            run.output.tools.contains(&String::from("search"))
        })
        .check("shouted", |run| run.output.text.ends_with('!'))
        .check("brief", |_| Score::pass().with_reason("12 characters"))
        .check("second_trial", |run| run.trial == 2);
    let report = block_on(eval.run()).unwrap();
    assert_eq!(
        report.runs()[0].outcomes(),
        [
            Outcome::Scored(Score::pass()),
            Outcome::Scored(Score::new(0.0, false).unwrap()),
            Outcome::Scored(Score::pass().with_reason("12 characters")),
            Outcome::Scored(Score::new(0.0, false).unwrap()),
        ]
    );
    assert_eq!(report.scorers()[1].name(), "shouted");
    assert_eq!(report.scorers()[1].failures()[0].reason(), None);
}

#[test]
fn an_eval_with_adapters_can_be_spawned_on_a_multithreaded_runtime() {
    fn assert_send<T: Send + 'static>(value: T) -> T {
        value
    }
    let judge = async |_: &str| {
        wait(1).await;
        Ok(String::from("PASS"))
    };
    let limit = String::from("limit").len();
    let rubric = Rubric::new("right", "It names the capital.", judge);
    let eval = Eval::new([case("Paris")], agent)
        .scorer(named(
            "judge",
            when(|_| true, on(|r: &Reply| &r.text, rubric)),
        ))
        .check("long", move |run| run.output.text.len() > limit);
    let report = block_on(assert_send(eval.run())).unwrap();
    assert_eq!(report.scorers()[0].pass_rate(), Some(1.0));
    assert_eq!(report.scorers()[1].pass_rate(), Some(1.0));
}
