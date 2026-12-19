use std::future::ready;

use crate::{Case, Context, Error, Score, Scorer};

/// Limits `scorer` to the cases that `applies` is true for. The rest are skipped.
///
/// ```
/// use evaluate::{Case, Contains, Eval, when};
///
/// let cases = [
///     Case::new("france", "What is the capital of France?").with_expected("Paris"),
///     Case::new("poem", "Write a poem about the sea.").with_tag("creative"),
/// ];
/// let subject = async |_: &&str| Ok("Paris");
///
/// let eval = Eval::new(cases, subject)
///     .scorer(when(|case| !case.tags.iter().any(|tag| tag == "creative"), Contains));
/// ```
pub fn when<I, E, F, T>(applies: F, scorer: T) -> When<F, T>
where
    F: Fn(&Case<I, E>) -> bool,
{
    When { applies, scorer }
}

/// A scorer limited to some cases, made by [`when`]. It keeps the scorer's name.
#[derive(Debug, Clone, Copy)]
pub struct When<F, T> {
    applies: F,
    scorer: T,
}

impl<I, O, E, F, T> Scorer<I, O, E> for When<F, T>
where
    F: Fn(&Case<I, E>) -> bool,
    T: Scorer<I, O, E>,
{
    fn name(&self) -> &str {
        self.scorer.name()
    }

    fn applies_to(&self, case: &Case<I, E>) -> bool {
        (self.applies)(case) && self.scorer.applies_to(case)
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        self.scorer.score(context).await
    }
}

/// Has `scorer` judge one part of the output instead of all of it.
///
/// This is for subjects that return a struct, such as an agent's answer with the tools it called.
/// The closure needs its argument's type, and has to be written inside the call: a closure bound
/// with `let` first can't return a borrow of its argument in Rust, so a part used by several
/// scorers is a `fn` instead.
///
/// ```
/// use evaluate::{Case, Contains, Eval, on};
///
/// struct Reply {
///     text: String,
///     tools: Vec<String>,
/// }
///
/// let cases = [Case::new("france", "What is the capital of France?").with_expected("Paris")];
/// // Stands in for an agent.
/// let agent = async |_: &&str| {
///     Ok(Reply {
///         text: String::from("It is Paris."),
///         tools: vec![String::from("search")],
///     })
/// };
///
/// let eval = Eval::new(cases, agent)
///     .scorer(on(|reply: &Reply| &reply.text, Contains))
///     .check("searched", |run| run.output.tools.iter().any(|tool| tool == "search"));
/// ```
pub fn on<O, P, F, T>(part: F, scorer: T) -> On<F, T>
where
    F: Fn(&O) -> &P,
{
    On { part, scorer }
}

/// A scorer that judges part of the output, made by [`on`]. It keeps the scorer's name, so use
/// [`named`] to have the same scorer judge two parts.
#[derive(Debug, Clone, Copy)]
pub struct On<F, T> {
    part: F,
    scorer: T,
}

/// A closure from an output to a part of it. The impl for [`On`] couldn't name the part's type
/// without this.
pub trait Part<O> {
    /// The part's type.
    type Part;

    /// Borrows the part.
    fn part<'a>(&self, output: &'a O) -> &'a Self::Part;
}

impl<O, P, F> Part<O> for F
where
    F: Fn(&O) -> &P,
{
    type Part = P;

    fn part<'a>(&self, output: &'a O) -> &'a P {
        self(output)
    }
}

impl<I, O, E, F, T> Scorer<I, O, E> for On<F, T>
where
    F: Part<O>,
    T: Scorer<I, F::Part, E>,
{
    fn name(&self) -> &str {
        self.scorer.name()
    }

    fn applies_to(&self, case: &Case<I, E>) -> bool {
        self.scorer.applies_to(case)
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        let part = Context {
            case: context.case,
            output: self.part.part(context.output),
            duration: context.duration,
            trial: context.trial,
        };
        self.scorer.score(part).await
    }
}

/// Gives `scorer` another name in the report.
///
/// ```
/// use evaluate::{Contains, named, on};
///
/// struct Email {
///     subject: String,
///     body: String,
/// }
///
/// let in_subject = named("in_subject", on(|email: &Email| &email.subject, Contains));
/// let in_body = named("in_body", on(|email: &Email| &email.body, Contains));
/// ```
pub fn named<T>(name: impl Into<String>, scorer: T) -> Named<T> {
    Named {
        name: name.into(),
        scorer,
    }
}

/// A scorer with another name, made by [`named`].
#[derive(Debug, Clone)]
pub struct Named<T> {
    name: String,
    scorer: T,
}

impl<I, O, E, T> Scorer<I, O, E> for Named<T>
where
    T: Scorer<I, O, E>,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn applies_to(&self, case: &Case<I, E>) -> bool {
        self.scorer.applies_to(case)
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        self.scorer.score(context).await
    }
}

/// A closure as a scorer, made by [`Eval::check`](crate::Eval::check).
#[derive(Debug, Clone)]
pub struct Check<F> {
    pub(crate) name: String,
    pub(crate) check: F,
}

impl<I, O, E, F, R> Scorer<I, O, E> for Check<F>
where
    F: Fn(Context<'_, I, O, E>) -> R,
    R: Into<Score>,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Ok((self.check)(context).into()))
    }
}
