/// What can go wrong in an eval.
///
/// ```
/// use evaluate::Error;
///
/// fn parse(reply: &str) -> Result<u32, Error> {
///     reply.parse().map_err(Error::subject)
/// }
///
/// assert!(matches!(parse("forty-two"), Err(Error::Subject(_))));
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The subject produced no output. The cause is the error's
    /// [`source`](std::error::Error::source).
    #[error("the subject failed")]
    Subject(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// A scorer reached no verdict. The cause is the error's
    /// [`source`](std::error::Error::source).
    #[error("the scorer failed")]
    Scorer(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// Two cases of an eval have this id.
    #[error("more than one case has the id {0:?}")]
    DuplicateCaseId(String),

    /// Two scorers of an eval have this name.
    #[error("more than one scorer has the name {0:?}")]
    DuplicateScorerName(String),

    /// Two metrics of an eval have this name.
    #[error("more than one metric has the name {0:?}")]
    DuplicateMetricName(String),

    /// [`Eval::rescore`](crate::Eval::rescore) got a report that doesn't go with its cases: only
    /// one of them has a case with this id.
    #[error("the case {0:?} is not in both the eval and the report")]
    CaseMismatch(String),

    /// JSON couldn't be read or written. The cause is the error's
    /// [`source`](std::error::Error::source). Only the `json` feature's methods return this.
    #[error("the JSON could not be read or written")]
    Json(#[source] Box<dyn std::error::Error + Send + Sync>),

    /// A score's value was NaN or outside `0.0..=1.0`.
    #[error("score {0} is not between 0 and 1")]
    ScoreOutOfRange(f64),
}

impl Error {
    /// An [`Error::Subject`] caused by `cause`: any error, or a message.
    pub fn subject(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Subject(cause.into())
    }

    /// An [`Error::Scorer`] caused by `cause`: any error, or a message.
    pub fn scorer(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Scorer(cause.into())
    }

    /// The error and everything that caused it, on one line.
    pub(crate) fn describe(&self) -> String {
        let mut description = self.to_string();
        let mut source = std::error::Error::source(self);
        while let Some(cause) = source {
            description.push_str(": ");
            description.push_str(&cause.to_string());
            source = cause.source();
        }
        description
    }
}
