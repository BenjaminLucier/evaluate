//! Trials, tags, groups and metrics, and what a report makes of them.
//! Run with `cargo run --example reports`.

use std::cell::Cell;

use evaluate::{Case, Contains, Error, Eval, Report, on};

/// What the support bot returns: its answer, and what the call cost.
struct Reply {
    text: String,
    tokens: u32,
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: cases
    let cases = [
        Case::new("refund-window", "How long do I have to ask for a refund?")
            .with_expected("30 days")
            .with_tag("refunds"),
        Case::new("refund-method", "How is a refund paid?")
            .with_expected("original payment method")
            .with_tag("refunds"),
        Case::new("ship-time", "How long does shipping take?")
            .with_expected("3 to 5 working days")
            .with_tag("shipping"),
        Case::new("ship-abroad", "Do you ship abroad?")
            .with_expected("to the EU and the UK")
            .with_tag("shipping"),
        Case::new("ship-cost", "What does shipping cost?")
            .with_expected("free over 50 euros")
            .with_tag("shipping"),
    ];
    // ANCHOR_END: cases

    // A stand-in for a support bot that gets the refund method right only every other time.
    let calls = Cell::new(0);
    let bot = async |question: &&str| {
        calls.set(calls.get() + 1);
        let text = match *question {
            "How long do I have to ask for a refund?" => "You have 30 days.",
            "How is a refund paid?" if calls.get() % 2 == 0 => "To your original payment method.",
            "How is a refund paid?" => "As store credit.",
            "How long does shipping take?" => "It takes 3 to 5 working days.",
            "Do you ship abroad?" => "We ship to the EU and the UK.",
            _ => "Shipping is free over 50 euros.",
        };
        let tokens = 40 + u32::try_from(text.len()).expect("a short reply");
        Ok(Reply {
            text: text.into(),
            tokens,
        })
    };

    // ANCHOR: eval
    let report = Eval::new(cases.clone(), &bot)
        .scorer(on(|reply: &Reply| &reply.text, Contains))
        .metric("cost", |run| f64::from(run.output.tokens) * 0.000_002)
        .trials(4)
        .metadata("model", "support-bot-v3")
        .run()
        .await?;

    println!("{report}");
    // ANCHOR_END: eval
    println!();
    // ANCHOR: tagged
    println!("{}", report.tagged("refunds"));
    // ANCHOR_END: tagged
    println!();
    // ANCHOR: code
    let contains = &report.scorers()[0];
    println!("mean {:.3}", contains.mean().expect("something was scored"));
    println!(
        "interval {:.3?}",
        contains.interval().expect("something was scored")
    );
    println!(
        "pass rate {:.3}",
        contains.pass_rate().expect("something was scored")
    );
    println!(
        "all 4 trials pass {:.3}",
        contains.all_pass(4).expect("4 trials")
    );
    println!("flaky {:?}", contains.flaky_cases());
    // ANCHOR_END: code
    check_summary(&report);
    println!();
    // ANCHOR: groups
    // The refund questions come from one policy page, and the shipping ones from another.
    let grouped = cases.into_iter().map(|case| {
        let page = if case.id.starts_with("refund") {
            "refund-policy"
        } else {
            "shipping-policy"
        };
        case.with_group(page)
    });
    let report = Eval::new(grouped, &bot)
        .scorer(on(|reply: &Reply| &reply.text, Contains))
        .trials(4)
        .run()
        .await?;
    println!("{report}");
    // ANCHOR_END: groups
    check_groups(&report);
    Ok(())
}

fn close(value: Option<f64>, expected: f64, within: f64) {
    let value = value.expect("a value");
    assert!(
        (value - expected).abs() < within,
        "{value} is not {expected}"
    );
}

/// What the page reads from the summary, from code, and from the report narrowed to a tag.
fn check_summary(report: &Report<Reply>) {
    let contains = &report.scorers()[0];
    // (0.5 + 1 + 1 + 1 + 1) / 5, and 18 of 20 runs.
    close(contains.mean(), 0.9, 1e-12);
    let (low, high) = contains.interval().unwrap();
    close(Some(low), 0.601, 5e-4);
    close(Some(high), 1.0, 5e-4);
    assert_eq!((contains.n(), contains.cases()), (20, 5));
    close(contains.pass_rate(), 0.9, 1e-12);
    assert_eq!(contains.failing_cases(), ["refund-method"]);
    assert_eq!(contains.flaky_cases(), ["refund-method"]);
    close(contains.all_pass(4), 0.8, 1e-12);
    close(contains.any_pass(4), 1.0, 1e-12);
    assert_eq!(report.metadata()["model"], "support-bot-v3");
    // By tag, and the cost of the 20 runs.
    let by_tag = |tag| report.tagged(tag).scorers()[0].mean();
    close(by_tag("refunds"), 0.75, 1e-12);
    close(by_tag("shipping"), 1.0, 1e-12);
    let cost = &report.metrics()[0];
    assert_eq!(cost.n(), 20);
    close(Some(cost.total()), 0.002_64, 5e-9);
    close(cost.mean(), 0.000_132, 5e-10);
    close(cost.min(), 0.000_112, 5e-10);
    close(cost.max(), 0.000_144, 5e-10);

    // Narrowed to a tag, every number is worked out again, and two cases say almost nothing.
    let refunds = report.tagged("refunds");
    let tagged = &refunds.scorers()[0];
    close(tagged.mean(), 0.75, 1e-12);
    assert_eq!(tagged.interval(), Some((0.0, 1.0)));
    assert_eq!((tagged.n(), tagged.cases()), (8, 2));
    close(tagged.pass_rate(), 0.75, 1e-12);
    assert_eq!(tagged.flaky_cases(), ["refund-method"]);
    close(tagged.all_pass(4), 0.5, 1e-12);
    close(tagged.any_pass(4), 1.0, 1e-12);
    let cost = &refunds.metrics()[0];
    assert_eq!(cost.n(), 8);
    close(Some(cost.total()), 0.000_968, 5e-10);
    close(cost.mean(), 0.000_121, 5e-10);
}

/// The same mean, but an interval that counts two groups, and a design effect of 1.44.
fn check_groups(report: &Report<Reply>) {
    let contains = &report.scorers()[0];
    close(contains.mean(), 0.9, 1e-12);
    assert_eq!(contains.interval(), Some((0.0, 1.0)));
    assert_eq!((contains.cases(), contains.groups()), (5, 2));
    let design_effect = contains.design_effect().unwrap();
    close(Some(design_effect), 1.44, 5e-3);
    // Worth about 3.5 unrelated cases.
    close(Some(5.0 / design_effect), 3.5, 0.05);
    close(contains.all_pass(4), 0.8, 1e-12);
}
