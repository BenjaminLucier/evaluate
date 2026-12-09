use std::fmt;
use std::future::ready;
use std::marker::PhantomData;

use serde::de::DeserializeOwned;

use crate::{Context, Error, Score, Scorer};

/// Passes when the output is JSON that reads as a `T`, such as a struct that derives serde's
/// `Deserialize`. Called `valid_json` in the report. A fail gives serde's reason.
///
/// [`any`](ValidJson::any) passes any valid JSON.
///
/// ```
/// use evaluate::{Case, Eval, ValidJson};
///
/// #[derive(serde::Deserialize)]
/// struct Order {
///     item: String,
///     quantity: u32,
/// }
///
/// let cases = [Case::<&str>::new("pens", "I'd like three pens.")];
/// let subject = async |_: &&str| Ok(r#"{"item": "pen", "quantity": 3}"#);
///
/// let eval = Eval::new(cases, subject).scorer(ValidJson::<Order>::new());
/// ```
#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
pub struct ValidJson<T = serde_json::Value>(PhantomData<fn() -> T>);

impl ValidJson {
    /// Passes any valid JSON.
    pub fn any() -> Self {
        Self(PhantomData)
    }
}

impl<T> ValidJson<T> {
    /// Passes JSON that reads as a `T`.
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<T> Default for ValidJson<T> {
    fn default() -> Self {
        Self::new()
    }
}

// Derived, these would need `T` to implement them too.
impl<T> fmt::Debug for ValidJson<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ValidJson<{}>", std::any::type_name::<T>())
    }
}

impl<T> Clone for ValidJson<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ValidJson<T> {}

impl<I, O, E, T> Scorer<I, O, E> for ValidJson<T>
where
    O: AsRef<str>,
    T: DeserializeOwned,
{
    fn name(&self) -> &'static str {
        "valid_json"
    }

    fn score(&self, context: Context<'_, I, O, E>) -> impl Future<Output = Result<Score, Error>> {
        ready(Ok(
            match serde_json::from_str::<T>(context.output.as_ref()) {
                Ok(_) => Score::pass(),
                Err(error) => Score::fail(error.to_string()),
            },
        ))
    }
}
