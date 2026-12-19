//! Evaluation harness for LLM applications and agents.
//!
//! An [`Eval`] runs a [`Subject`] (the prompt, chain or agent under test) on a list of [`Case`]s,
//! has each [`Scorer`] judge every output, and sums up the [`Score`]s in a [`Report`].
//!
//! The crate opens no files or connections and brings no async runtime: await
//! [`Eval::run`] on whichever one you use.
//!
//! The [recipes] cover timeouts, retries, long evals, panics, checks per case, testing a judge and
//! CI.
//!
//! # Features
//!
//! - `json`, off by default: read cases from JSONL with `Case::read_jsonl`, save and load reports
//!   with `Report::write_json` and `Report::read_json`, and log runs with `Run::write_jsonl` and
//!   `Run::read_jsonl`. Adds serde and `serde_json`.
//!
//! # Example
//!
//! ```
//! use evaluate::{Case, Contains, Error, Eval, ExactMatch};
//!
//! # fn block_on<F: Future>(future: F) -> F::Output {
//! #     let mut future = std::pin::pin!(future);
//! #     let mut context = std::task::Context::from_waker(std::task::Waker::noop());
//! #     loop {
//! #         if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut context) {
//! #             return output;
//! #         }
//! #     }
//! # }
//! # block_on(async {
//! let cases = vec![
//!     Case::new("france", "What is the capital of France?").with_expected("Paris"),
//!     Case::new("japan", "What is the capital of Japan?").with_expected("Tokyo"),
//!     Case::new("atlantis", "What is the capital of Atlantis?").with_expected("unknown"),
//! ];
//!
//! // Stands in for a call to a model.
//! let subject = async |question: &&str| {
//!     if question.contains("France") {
//!         Ok("Paris")
//!     } else if question.contains("Japan") {
//!         Ok("It is Tokyo.")
//!     } else {
//!         Err(Error::subject("the model timed out"))
//!     }
//! };
//!
//! let report = Eval::new(cases, subject)
//!     .scorer(ExactMatch)
//!     .scorer(Contains)
//!     .run()
//!     .await?;
//!
//! assert_eq!(
//!     report.to_string(),
//!     "\
//! exact_match: mean 0.500 (95% CI 0.100-0.900), passed 1/2 (50.0%), 1 error
//!   failing: japan
//!   errors: atlantis
//! contains: mean 1.000 (95% CI 0.289-1.000), passed 2/2 (100.0%), 1 error
//!   errors: atlantis"
//! );
//! # Ok::<(), Error>(())
//! # })
//! # .unwrap();
//! ```

#![cfg_attr(docsrs, feature(doc_cfg))]
#![deny(missing_docs)]

mod adapters;
mod agreement;
mod case;
mod classes;
mod combine;
mod compare;
mod concurrent;
mod context;
mod error;
mod eval;
mod gate;
#[cfg(feature = "json")]
mod json;
mod judge;
mod jury;
mod lists;
mod metric;
pub mod normalize;
mod pairwise;
mod report;
mod retrieval;
mod sample_size;
mod score;
mod scorer;
mod scorers;
mod semantic;
mod stats;
mod subject;
mod text;
#[cfg(feature = "json")]
mod valid_json;

pub use adapters::{Check, Named, On, When, named, on, when};
pub use agreement::Agreement;
pub use case::Case;
pub use classes::Classes;
pub use combine::{Combined, Parts, all_of, at_least};
pub use compare::{Comparison, MetadataChange, MetricComparison, ScorerComparison, Trend, Verdict};
pub use context::Context;
pub use error::Error;
pub use eval::Eval;
pub use gate::{Breach, Breaches, Gate};
pub use judge::{Debugged, Judge, Rubric, Show};
pub use jury::Jury;
pub use lists::{Overlap, ToolCalls};
pub use metric::{Measured, MetricReport};
pub use pairwise::Pairwise;
pub use report::{ErroredRun, Failure, Outcome, Report, Run, ScorerReport};
pub use retrieval::Retrieval;
pub use sample_size::{cases_for_margin, cases_to_detect};
pub use score::Score;
pub use scorer::{Contains, ExactMatch, Scorer, Within};
pub use semantic::{Embed, Semantic, cosine};
pub use subject::Subject;
pub use text::Similarity;
#[cfg(feature = "json")]
pub use valid_json::ValidJson;

#[cfg(any(doc, doctest))]
#[doc = include_str!("../docs/recipes.md")]
pub mod recipes {}

/// Compiles the README's example.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
