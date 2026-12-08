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

    /// A score's value was NaN or outside `0.0..=1.0`.
    #[error("score {0} is not between 0 and 1")]
    ScoreOutOfRange(f64),
}

impl Error {
    /// An [`Error::Subject`] caused by `cause`: any error, or a message.
    pub fn subject(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self::Subject(cause.into())
    }
}
