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

    let close = |value: Option<f64>, expected: f64| {
        assert!(
            (value.unwrap() - expected).abs() < 5e-4,
            "{value:?} is not {expected}"
        );
    };
    let accuracy = &report.scorers()[0];
    close(accuracy.mean(), 0.857);
    let (low, high) = accuracy.interval().unwrap();
    close(Some(low), 0.464);
    close(Some(high), 0.990);
    assert_eq!(accuracy.failing_cases(), ["m4"]);

    let classes = report.classes(&cases, |team| *team);
    assert_eq!(classes.labels(), [&"accounts", &"billing", &"shipping"]);
    assert_eq!(classes.n(), 7);
    close(classes.accuracy(), 6.0 / 7.0);
    close(classes.macro_f1(), 0.867);
    close(classes.kappa(), 0.788);
    // Each class: precision, recall, f1 and how many runs have it as the right class.
    for (team, precision, recall, f1, support) in [
        ("accounts", 0.667, 1.0, 0.8, 2),
        ("billing", 1.0, 0.667, 0.8, 3),
        ("shipping", 1.0, 1.0, 1.0, 2),
    ] {
        close(classes.precision(&team), precision);
        close(classes.recall(&team), recall);
        close(classes.f1(&team), f1);
        assert_eq!(classes.support(&team), support);
    }
    // The matrix: right classes down the side, predicted across. The one mistake is the invoice.
    let teams = ["accounts", "billing", "shipping"];
    let matrix = teams.map(|truth| teams.map(|predicted| classes.count(&truth, &predicted)));
    assert_eq!(matrix, [[2, 0, 0], [1, 2, 0], [0, 0, 2]]);
    assert_eq!(classes.wrong_cases(), ["m4"]);
    // Sending everything to billing would be right 3 times out of 7.
    assert_eq!(classes.support(&"billing"), 3);
    Ok(())
}
