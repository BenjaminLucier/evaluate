//! Trials, tags, groups and metrics, and what a report makes of them.
//! Run with `cargo run --example reports`.

use std::cell::Cell;

use evaluate::{Case, Contains, Error, Eval, on};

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
    Ok(())
}
