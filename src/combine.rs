use std::fmt;

use crate::{Case, Context, Error, Score, Scorer};

/// One scorer that passes when every one of `parts` passes, such as an answer that has to be right
/// and short and polite. When it fails, its reason names each part that failed, with that part's
/// own reason.
///
/// `parts` is a tuple of up to 8 scorers, or a `Vec` of scorers of one type. The score is the
/// lowest of the parts' scores. Parts that don't [apply](Scorer::applies_to) to a case are left
/// out, and the combined scorer applies to a case when any part does. The parts run one after the
/// other, and an error in any of them is an error for the whole, naming the part.
///
/// ```
/// use evaluate::{Case, Contains, Eval, all_of, named, on};
///
/// struct Email {
///     subject: String,
///     body: String,
/// }
///
/// let cases = [Case::new("refund", "Tell the customer about the refund.").with_expected("refund")];
/// // Stands in for a model.
/// let writer = async |_: &&str| {
///     Ok(Email {
///         subject: String::from("Your order"),
///         body: String::from("Your refund is on its way."),
///     })
/// };
///
/// // Fails with the reason: in_subject: the output does not contain "refund"
/// let eval = Eval::new(cases, writer).scorer(all_of(
///     "mentioned",
///     (
///         named("in_subject", on(|email: &Email| &email.subject, Contains)),
///         named("in_body", on(|email: &Email| &email.body, Contains)),
///     ),
/// ));
/// ```
pub fn all_of<T>(name: impl Into<String>, parts: T) -> Combined<T> {
    Combined {
        name: name.into(),
        needed: None,
        parts,
    }
}

/// One scorer that passes when at least `k` of `parts` pass, such as two of three judges. When some
/// parts fail, its reason names each of them, with that part's own reason.
///
/// The score is the `k`th highest of the parts' scores, so with scores of 0 and 1 it is 1 exactly
/// when the combined scorer passes. Otherwise it works like [`all_of`], which is `at_least` with
/// every part.
pub fn at_least<T>(k: usize, name: impl Into<String>, parts: T) -> Combined<T> {
    Combined {
        name: name.into(),
        needed: Some(k),
        parts,
    }
}

/// Several scorers as one, made by [`all_of`] or [`at_least`].
#[derive(Debug, Clone)]
pub struct Combined<T> {
    name: String,
    /// How many parts have to pass; `None` for all that apply.
    needed: Option<usize>,
    parts: T,
}

/// The scorers that [`all_of`] and [`at_least`] combine: a tuple of up to 8 scorers, or a `Vec` of
/// scorers of one type.
pub trait Parts<I, O, E> {
    /// How many parts there are.
    fn count(&self) -> usize;

    /// The name of the part at `index`.
    fn name(&self, index: usize) -> &str;

    /// Whether the part at `index` applies to `case`.
    fn applies_to(&self, index: usize, case: &Case<I, E>) -> bool;

    /// Scores with the part at `index`.
    ///
    /// # Errors
    ///
    /// The part's error.
    #[expect(
        async_fn_in_trait,
        reason = "Subject's futures can't be required to be Send, so neither are these"
    )]
    async fn score(&self, index: usize, context: Context<'_, I, O, E>) -> Result<Score, Error>;
}

impl<I, O, E, T> Parts<I, O, E> for Vec<T>
where
    T: Scorer<I, O, E>,
{
    fn count(&self) -> usize {
        self.len()
    }

    fn name(&self, index: usize) -> &str {
        self[index].name()
    }

    fn applies_to(&self, index: usize, case: &Case<I, E>) -> bool {
        self[index].applies_to(case)
    }

    async fn score(&self, index: usize, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        self[index].score(context).await
    }
}

macro_rules! tuple_parts {
    ($count:literal: $($index:tt $part:ident),+) => {
        impl<I, O, E, $($part),+> Parts<I, O, E> for ($($part,)+)
        where
            $($part: Scorer<I, O, E>),+
        {
            fn count(&self) -> usize {
                $count
            }

            fn name(&self, index: usize) -> &str {
                match index {
                    $($index => self.$index.name(),)+
                    _ => panic!("there are only {} parts", $count),
                }
            }

            fn applies_to(&self, index: usize, case: &Case<I, E>) -> bool {
                match index {
                    $($index => self.$index.applies_to(case),)+
                    _ => panic!("there are only {} parts", $count),
                }
            }

            async fn score(
                &self,
                index: usize,
                context: Context<'_, I, O, E>,
            ) -> Result<Score, Error> {
                match index {
                    $($index => self.$index.score(context).await,)+
                    _ => panic!("there are only {} parts", $count),
                }
            }
        }
    };
}

tuple_parts!(1: 0 A);
tuple_parts!(2: 0 A, 1 B);
tuple_parts!(3: 0 A, 1 B, 2 C);
tuple_parts!(4: 0 A, 1 B, 2 C, 3 D);
tuple_parts!(5: 0 A, 1 B, 2 C, 3 D, 4 F);
tuple_parts!(6: 0 A, 1 B, 2 C, 3 D, 4 F, 5 G);
tuple_parts!(7: 0 A, 1 B, 2 C, 3 D, 4 F, 5 G, 6 H);
tuple_parts!(8: 0 A, 1 B, 2 C, 3 D, 4 F, 5 G, 6 H, 7 J);

impl<I, O, E, T> Scorer<I, O, E> for Combined<T>
where
    T: Parts<I, O, E>,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn applies_to(&self, case: &Case<I, E>) -> bool {
        (0..self.parts.count()).any(|index| self.parts.applies_to(index, case))
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        let mut values = Vec::new();
        let mut failures = Vec::new();
        for index in 0..self.parts.count() {
            if !self.parts.applies_to(index, context.case) {
                continue;
            }
            let name = self.parts.name(index);
            let score = self
                .parts
                .score(index, context)
                .await
                .map_err(|error| part_error(name, error))?;
            values.push(score.value());
            if !score.passed() {
                let reason = score.reason().unwrap_or("failed");
                failures.push(format!("{name}: {reason}"));
            }
        }
        let applied = values.len();
        let needed = self.needed.unwrap_or(applied);
        let passed = applied - failures.len() >= needed;
        values.sort_by(|a, b| b.total_cmp(a));
        let value = match needed {
            0 => 1.0,
            needed => values.get(needed - 1).copied().unwrap_or(0.0),
        };
        let score = Score::new(value, passed)?;
        Ok(match (self.needed, failures.is_empty()) {
            (_, true) if applied >= needed => score,
            (None, _) => score.with_reason(failures.join("\n")),
            (Some(_), _) => {
                let count = applied - failures.len();
                let mut reason = format!("{count} of {applied} passed, {needed} needed");
                for failure in &failures {
                    reason.push('\n');
                    reason.push_str(failure);
                }
                score.with_reason(reason)
            }
        })
    }
}

/// An error in one part, naming it.
#[derive(Debug)]
struct PartFailed {
    name: String,
    cause: Box<dyn std::error::Error + Send + Sync>,
}

impl fmt::Display for PartFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl std::error::Error for PartFailed {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.cause)
    }
}

fn part_error(name: &str, error: Error) -> Error {
    let cause = match error {
        Error::Scorer(cause) => cause,
        other => Box::new(other),
    };
    Error::scorer(PartFailed {
        name: name.to_owned(),
        cause,
    })
}
