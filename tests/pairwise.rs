//! Comparing an output with another answer, in both orders.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;

use common::block_on;
use evaluate::{Case, Context, Error, Eval, Outcome, Pairwise, Score, Scorer};

/// The score a comparison gives when its judge replies with `replies`, one after the other, and
/// the prompts it sent.
fn compare(replies: &[&str]) -> (Result<Score, Error>, Vec<String>) {
    let replies = RefCell::new(replies.iter().copied().collect::<VecDeque<_>>());
    let prompts = RefCell::new(Vec::new());
    let judge = async |prompt: &str| {
        prompts.borrow_mut().push(prompt.to_owned());
        let reply = replies.borrow_mut().pop_front().expect("no more replies");
        Ok(reply.to_owned())
    };
    let case = Case::new("capital", "What is the capital of France?").with_expected("Lyon.");
    let pairwise = Pairwise::new("better", "The answer is right.", judge);
    let score = block_on(pairwise.score(Context::new(&case, &"Paris.")));
    (score, prompts.into_inner())
}

fn judged(replies: &[&str]) -> Result<Score, Error> {
    compare(replies).0
}

#[test]
fn the_output_wins_when_the_judge_prefers_it_in_both_orders() {
    let score = judged(&["Paris is right.\nA", "Paris is right.\nB"]).unwrap();
    assert_eq!(score.value(), 1.0);
    assert!(score.passed());
}

#[test]
fn the_output_loses_when_the_judge_prefers_the_other_answer_in_both_orders() {
    let score = judged(&["Lyon is right.\nB", "Lyon is right.\nA"]).unwrap();
    assert_eq!(score.value(), 0.0);
    assert!(!score.passed());
}

#[test]
fn a_judge_that_prefers_whichever_answer_comes_first_gives_a_tie() {
    let score = judged(&["The first one.\nA", "The first one.\nA"]).unwrap();
    assert_eq!(score.value(), 0.5);
    assert!(score.passed());
    assert!(
        score
            .reason()
            .unwrap()
            .starts_with("The judge preferred whichever answer came first, so this is a tie.")
    );

    let second = judged(&["The second one.\nB", "The second one.\nB"]).unwrap();
    assert_eq!(second.value(), 0.5);
    assert!(second.reason().unwrap().contains("came second"));
}

#[test]
fn a_tie_in_either_order_is_a_tie() {
    for replies in [["Same.\nTIE", "Paris.\nB"], ["Paris.\nA", "Same.\nTIE"]] {
        let score = judged(&replies).unwrap();
        assert_eq!(score.value(), 0.5, "{replies:?}");
        assert!(score.passed());
    }
}

#[test]
fn the_reason_gives_both_explanations() {
    let score = judged(&["Paris is the capital.\nA", "Lyon is not.\nB"]).unwrap();
    assert_eq!(
        score.reason(),
        Some("With the output first: Paris is the capital.\nWith the output second: Lyon is not.")
    );
}

#[test]
fn the_judge_sees_the_output_first_and_then_second() {
    let (_, prompts) = compare(&["A", "B"]);
    assert_eq!(prompts.len(), 2);
    for part in [
        "Input: \"What is the capital of France?\"",
        "Criterion: The answer is right.",
        "only A, B or TIE",
    ] {
        assert!(prompts[0].contains(part), "{part}");
        assert!(prompts[1].contains(part), "{part}");
    }
    assert!(prompts[0].contains("Answer A: \"Paris.\"\nAnswer B: \"Lyon.\""));
    assert!(prompts[1].contains("Answer A: \"Lyon.\"\nAnswer B: \"Paris.\""));
}

#[test]
fn case_punctuation_and_the_word_answer_around_the_verdict_do_not_matter() {
    let score = judged(&["Fine.\n**Answer A**", "Fine.\n`b`."]).unwrap();
    assert_eq!(score.value(), 1.0);
    let tie = judged(&["Fine.\ntie.", "Fine.\nTie"]).unwrap();
    assert_eq!(tie.value(), 0.5);
}

#[test]
fn a_reply_without_a_clear_verdict_is_an_error() {
    for reply in [
        "",
        "C",
        "A or B",
        "Both are fine.",
        "A\nAnything else?",
        "Answers A",
    ] {
        assert!(
            matches!(judged(&[reply, "B"]), Err(Error::Scorer(_))),
            "{reply:?}"
        );
    }
}

#[test]
fn a_verdict_needs_no_reason() {
    let score = judged(&["B", "A"]).unwrap();
    assert_eq!(
        score.reason(),
        Some(
            "With the output first: the judge gave no reason\n\
             With the output second: the judge gave no reason"
        )
    );
}

#[test]
fn a_judge_that_fails_in_either_order_is_an_error() {
    let judge = async |prompt: &str| {
        if prompt.contains("Answer A: \"Lyon.\"") {
            Err(Error::scorer("timed out"))
        } else {
            Ok(String::from("A"))
        }
    };
    let case = Case::new("capital", "What is the capital of France?").with_expected("Lyon.");
    let pairwise = Pairwise::new("better", "The answer is right.", judge);
    let score = block_on(pairwise.score(Context::new(&case, &"Paris.")));
    assert!(matches!(score, Err(Error::Scorer(_))));
}

#[test]
fn cases_without_an_answer_to_compare_with_are_skipped() {
    let judge = async |_: &str| Ok(String::from("A"));
    let cases = [
        Case::new("compared", "Hello?").with_expected("Hi."),
        Case::new("alone", "Hello?"),
    ];
    let subject = async |_: &&str| Ok("Hello.");
    let eval = Eval::new(cases, subject).scorer(Pairwise::new("better", "It is warm.", judge));
    let report = block_on(eval.run()).unwrap();

    assert_eq!(report.runs()[1].outcomes(), &[Outcome::Skipped]);
    assert_eq!(report.scorers()[0].n(), 1);
    assert_eq!(report.scorers()[0].skipped(), 1);
}

#[test]
fn the_mean_is_the_win_rate_with_ties_as_half_a_win() {
    // Wins on "win", ties on "tie" and loses on "loss", whichever order the answers come in.
    let judge = async |prompt: &str| {
        let output_is = if prompt.contains("Answer A: \"new\"") {
            "A"
        } else {
            "B"
        };
        let other = if output_is == "A" { "B" } else { "A" };
        Ok(String::from(if prompt.contains("Input: \"win\"") {
            output_is
        } else if prompt.contains("Input: \"tie\"") {
            "TIE"
        } else {
            other
        }))
    };
    let cases = ["win", "win", "tie", "loss"]
        .into_iter()
        .enumerate()
        .map(|(i, input)| Case::new(i.to_string(), input).with_expected("old"));
    let subject = async |_: &&str| Ok("new");
    let eval = Eval::new(cases, subject).scorer(Pairwise::new("better", "It is good.", judge));
    let report = block_on(eval.run()).unwrap();

    let scorer = &report.scorers()[0];
    assert_eq!(scorer.mean(), Some(0.625));
    assert_eq!(scorer.pass_rate(), Some(0.75));
}
