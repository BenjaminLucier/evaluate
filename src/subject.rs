use crate::Error;

/// What is being evaluated: a prompt, a chain, an agent, or anything else that turns an input into
/// an output.
///
/// Async closures and functions that take `&I` and return `Result<O, Error>` are subjects already.
/// Implement the trait for a type that carries its own state:
///
/// ```
/// use evaluate::{Error, Subject};
///
/// struct Greeter {
///     greeting: String,
/// }
///
/// impl Subject<String> for Greeter {
///     type Output = String;
///
///     async fn run(&self, name: &String) -> Result<String, Error> {
///         Ok(format!("{}, {name}!", self.greeting))
///     }
/// }
/// ```
pub trait Subject<I> {
    /// What a run produces.
    type Output;

    /// Runs the subject once.
    ///
    /// # Errors
    ///
    /// [`Error::Subject`] when there is no output to score. The run then counts as an error,
    /// not a fail, for every scorer.
    #[expect(
        async_fn_in_trait,
        reason = "an async closure's future can't be required to be Send on stable Rust"
    )]
    async fn run(&self, input: &I) -> Result<Self::Output, Error>;
}

impl<I, O, F> Subject<I> for F
where
    F: AsyncFn(&I) -> Result<O, Error>,
{
    type Output = O;

    async fn run(&self, input: &I) -> Result<O, Error> {
        self(input).await
    }
}
