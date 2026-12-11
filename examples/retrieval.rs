//! Score the documents a search found for a RAG app, against the ones it should have found.
//! Run with `cargo run --example retrieval`.

use evaluate::{Case, Error, Eval, Retrieval};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: eval
    // Each case expects the ids of the documents that answer it.
    let cases = [
        Case::new("returns", "How do I return a jacket?").with_expected(vec!["returns-policy"]),
        Case::new("sizes", "Do the boots run small?")
            .with_expected(vec!["boot-sizing", "size-chart"]),
        Case::new("care", "Can I machine-wash wool?").with_expected(vec!["wool-care"]),
    ];
    // Stands in for a search: the ids it found, best first.
    let search = async |query: &&str| {
        Ok(match *query {
            "How do I return a jacket?" => vec!["returns-policy", "jacket-sizing", "shipping"],
            "Do the boots run small?" => vec!["boot-care", "boot-sizing", "returns-policy"],
            _ => vec!["cotton-care", "shipping", "returns-policy"],
        })
    };

    let report = Eval::new(cases, search)
        .scorer(Retrieval::hit_at(3))
        .scorer(Retrieval::recall_at(3))
        .scorer(Retrieval::reciprocal_rank())
        .scorer(Retrieval::ndcg_at(3))
        .run()
        .await?;
    println!("{report}");
    // ANCHOR_END: eval

    // Each measure: its name, mean, passes and failing cases.
    let expected = [
        ("hit@3", 0.667, 2, &["care"][..]),
        ("recall@3", 0.5, 1, &["sizes", "care"][..]),
        ("mrr", 0.5, 1, &["sizes", "care"][..]),
        ("ndcg@3", 0.462, 1, &["sizes", "care"][..]),
    ];
    assert_eq!(report.scorers().len(), expected.len());
    for (scorer, (name, mean, passed, failing)) in report.scorers().iter().zip(expected) {
        assert_eq!(scorer.name(), name);
        assert!((scorer.mean().unwrap() - mean).abs() < 5e-4);
        assert!((scorer.pass_rate().unwrap() - f64::from(passed) / 3.0).abs() < 1e-12);
        assert_eq!(scorer.failing_cases(), failing);
    }
    // `sizes` found one of its two documents, in second place; `care` found nothing.
    let sizes: Vec<_> = report.runs()[1]
        .outcomes()
        .iter()
        .map(|outcome| outcome.score().unwrap().value())
        .collect();
    assert_eq!(report.runs()[1].case_id(), "sizes");
    assert_eq!(sizes[1..3], [0.5, 0.5]);
    assert!((sizes[3] - 0.39).abs() < 0.005);
    let care = report.runs()[2].outcomes().iter();
    assert!(
        care.map(|outcome| outcome.score().unwrap().value())
            .all(|value| value.abs() < 1e-12)
    );
    Ok(())
}
