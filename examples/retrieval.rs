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
    Ok(())
}
