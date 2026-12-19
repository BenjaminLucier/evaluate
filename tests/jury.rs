//! Several judges that vote.

mod common;

use std::cell::Cell;

use common::{block_on, wait};
use evaluate::{Case, Context, Error, Judge, Jury, Pairwise, Rubric, Scorer};

/// A jury of judges that each give one reply, or fail where it is `None`.
fn jury(replies: &[Option<&'static str>]) -> Jury<impl Judge> {
    Jury::new(replies.iter().map(|reply| {
        let reply = *reply;
        async move |_: &str| {
            reply
                .map(String::from)
                .ok_or_else(|| Error::scorer("timed out"))
        }
    }))
}

#[test]
fn the_majority_verdict_wins_with_the_reasons_of_those_who_gave_it() {
    let reply = block_on(
        jury(&[
            Some("Kind.\nPASS"),
            Some("Rude.\nFAIL"),
            Some("Warm.\n**Pass**"),
        ])
        .ask("prompt"),
    )
    .unwrap();
    assert_eq!(reply, "2 of 3 judges agreed.\nKind.\nWarm.\nPASS");
}

#[test]
fn without_a_majority_the_jury_returns_an_error() {
    let error = block_on(jury(&[Some("PASS"), Some("FAIL")]).ask("prompt")).unwrap_err();
    assert!(matches!(error, Error::Scorer(_)));
    assert_eq!(
        std::error::Error::source(&error).unwrap().to_string(),
        "no majority among 2 judges: 1 \"PASS\", 1 \"FAIL\""
    );
}

#[test]
fn a_judge_that_fails_is_a_vote_for_nothing() {
    let reply = block_on(jury(&[Some("PASS"), Some("PASS"), None]).ask("prompt")).unwrap();
    assert_eq!(reply, "2 of 3 judges agreed.\nPASS");

    let error = block_on(jury(&[Some("PASS"), None, None]).ask("prompt")).unwrap_err();
    assert_eq!(
        std::error::Error::source(&error).unwrap().to_string(),
        "no majority among 3 judges: 1 \"PASS\", 2 failed"
    );
}

#[test]
fn a_rubric_reads_the_jury_like_one_judge() {
    let case = Case::<&str>::new("a", "question");
    let rubric = Rubric::new(
        "polite",
        "It is polite.",
        jury(&[Some("No.\nFAIL"), Some("Rude.\nFAIL"), Some("PASS")]),
    );
    let score = block_on(rubric.score(Context::new(&case, &"answer"))).unwrap();
    assert!(!score.passed());
    assert_eq!(score.reason(), Some("2 of 3 judges agreed.\nNo.\nRude."));
}

#[test]
fn a_pairwise_comparison_can_use_a_jury() {
    let case = Case::new("a", "question").with_expected("old");
    let pairwise = Pairwise::new(
        "better",
        "It is better.",
        jury(&[Some("TIE"), Some("tie"), Some("A")]),
    );
    let score = block_on(pairwise.score(Context::new(&case, &"new"))).unwrap();
    assert_eq!(score.value(), 0.5);
}

#[test]
fn the_judges_are_asked_at_the_same_time() {
    let running = Cell::new(0);
    let most = Cell::new(0);
    let judge = async |_: &str| {
        running.set(running.get() + 1);
        most.set(most.get().max(running.get()));
        wait(2).await;
        running.set(running.get() - 1);
        Ok(String::from("PASS"))
    };
    block_on(Jury::new([&judge, &judge, &judge]).ask("prompt")).unwrap();
    assert_eq!(most.get(), 3);
}

#[test]
fn a_labelled_verdict_votes_with_a_bare_one() {
    let reply = block_on(
        jury(&[
            Some("Kind.\nVerdict: PASS"),
            Some("Rude.\nFAIL"),
            Some("Warm.\nPASS"),
        ])
        .ask("prompt"),
    )
    .unwrap();
    assert_eq!(reply, "2 of 3 judges agreed.\nKind.\nWarm.\nVerdict: PASS");
}
