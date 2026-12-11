//! An agent: check its answer, the tools it called and what it cost, each on its own.
//! Run with `cargo run --example agent`.

use evaluate::{Case, Error, Eval, ToolCalls};

// ANCHOR: types
/// What the agent returns: its answer, and what it did on the way.
struct Reply {
    text: String,
    tools: Vec<&'static str>,
    tokens: u32,
}

/// What a case expects: the answer, and the tools that must be called.
#[derive(Debug)]
struct Expected {
    answer: &'static str,
    tools: &'static [&'static str],
}
// ANCHOR_END: types

/// Stands in for an agent with a search tool and a calculator.
async fn agent(question: &&str) -> Result<Reply, Error> {
    Ok(match *question {
        "Who wrote Middlemarch?" => Reply {
            text: "George Eliot wrote it.".into(),
            tools: vec!["search"],
            tokens: 310,
        },
        "What is 17% of 2,340?" => Reply {
            // Did the sum in its head instead of using the calculator.
            text: "It is 397.8.".into(),
            tools: vec![],
            tokens: 95,
        },
        _ => Reply {
            text: "The population is about 2.1 million, so 1.05 million.".into(),
            tools: vec!["calculator", "search"],
            tokens: 620,
        },
    })
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    // ANCHOR: eval
    let cases = [
        Case::new("author", "Who wrote Middlemarch?").with_expected(Expected {
            answer: "George Eliot",
            tools: &["search"],
        }),
        Case::new("percent", "What is 17% of 2,340?").with_expected(Expected {
            answer: "397.8",
            tools: &["calculator"],
        }),
        Case::new("half", "What is half the population of Paris?").with_expected(Expected {
            answer: "1.05 million",
            tools: &["search", "calculator"],
        }),
    ];

    let report = Eval::new(cases, agent)
        .check("answer", |run| {
            let expected = run.case.expected.as_ref().expect("every case has one");
            run.output.text.contains(expected.answer)
        })
        .check("tools", |run| {
            let expected = run.case.expected.as_ref().expect("every case has one");
            ToolCalls::in_order().compare(&run.output.tools, expected.tools)
        })
        .metric("tokens", |run| f64::from(run.output.tokens))
        .run()
        .await?;

    println!("{report:#}");
    // ANCHOR_END: eval

    // Every answer was right; two of three were reached the wrong way.
    let [answer, tools] = report.scorers() else {
        panic!("two scorers")
    };
    assert_eq!(answer.pass_rate(), Some(1.0));
    let (low, high) = answer.interval().unwrap();
    assert!((low - 0.380).abs() < 5e-4 && (high - 1.0).abs() < 5e-4);
    assert!((tools.mean().unwrap() - 1.0 / 3.0).abs() < 1e-12);
    let (low, high) = tools.interval().unwrap();
    assert!((low - 0.062).abs() < 5e-4 && (high - 0.795).abs() < 5e-4);
    let failures: Vec<_> = tools
        .failures()
        .iter()
        .map(|f| (f.case_id(), f.reason()))
        .collect();
    assert_eq!(
        failures,
        [
            ("percent", Some("missing \"calculator\"")),
            (
                "half",
                Some("the calls were [\"calculator\", \"search\"], out of order")
            ),
        ]
    );

    // The tokens: total, mean, lowest and highest.
    let tokens = &report.metrics()[0];
    assert_eq!(
        (tokens.name(), tokens.n(), tokens.total()),
        ("tokens", 3, 1025.0)
    );
    assert!((tokens.mean().unwrap() - 341.7).abs() < 0.05);
    assert_eq!((tokens.min(), tokens.max()), (Some(95.0), Some(620.0)));
    Ok(())
}
