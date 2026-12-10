//! A router that sends messages to a team: a confusion matrix and its measures.
//! Run with `cargo run --example classes`.

use evaluate::{Case, Error, Eval, ExactMatch};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: eval
    let cases = vec![
        Case::new("m1", "My card was charged twice.").with_expected("billing"),
        Case::new("m2", "I can't log in.").with_expected("accounts"),
        Case::new("m3", "Where is my parcel?").with_expected("shipping"),
        Case::new("m4", "Please update my invoice address.").with_expected("billing"),
        Case::new("m5", "Reset my password, please.").with_expected("accounts"),
        Case::new("m6", "The parcel arrived damaged.").with_expected("shipping"),
        Case::new("m7", "Why was I charged a fee?").with_expected("billing"),
    ];
    // Stands in for a model that picks a team. It sends invoices to accounts, not billing.
    let router = async |message: &&str| {
        Ok(if message.contains("parcel") {
            "shipping"
        } else if ["log in", "password", "invoice"]
            .iter()
            .any(|word| message.contains(word))
        {
            "accounts"
        } else {
            "billing"
        })
    };

    let report = Eval::new(cases.clone(), router)
        .scorer(ExactMatch)
        .run()
        .await?;
    println!("{report}\n");
    println!("{}", report.classes(&cases, |team| *team));
    // ANCHOR_END: eval
    Ok(())
}
