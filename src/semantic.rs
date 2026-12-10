use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::{Context, Error, Score, Scorer};

const NO_EXPECTED: &str = "the case has no expected value";

/// A model that turns text into an embedding, a vector of numbers. Any provider works.
///
/// Async closures and functions that take a `&str` and return `Result<Vec<f32>, Error>` are
/// embedders already. Implement the trait for a type that carries its own state.
pub trait Embed {
    /// Sends `text` to the model and returns its embedding.
    ///
    /// # Errors
    ///
    /// [`Error::Scorer`] when there is no embedding. The run then counts as an error, not a fail.
    #[expect(
        async_fn_in_trait,
        reason = "an async closure's future can't be required to be Send on stable Rust"
    )]
    async fn embed(&self, text: &str) -> Result<Vec<f32>, Error>;
}

impl<F> Embed for F
where
    F: AsyncFn(&str) -> Result<Vec<f32>, Error>,
{
    async fn embed(&self, text: &str) -> Result<Vec<f32>, Error> {
        self(text).await
    }
}

/// Scores text by how close its meaning is to the expected text: the cosine similarity of their
/// embeddings. For answers that can be right in other words, such as "it moved to Tuesday" for
/// "the meeting was rescheduled for Tuesday". Called `semantic` in the report.
///
/// The value is the cosine similarity, with anything below 0 counted as 0. A score passes when it
/// reaches the threshold. There is no default, because what counts as close depends on the model:
/// with some, unrelated sentences reach 0.7. Pick it from your own labels with
/// [`Report::agreement`](crate::Report::agreement). A case without an expected value fails.
///
/// Each text is embedded once: the scorer keeps every embedding it has made, by text, for as long
/// as it lives. Expected texts are embedded once however many trials there are, and so are outputs
/// that repeat. Two runs that need the same text at the same moment can both ask for it.
///
/// ```
/// use evaluate::{Case, Error, Eval, Semantic};
///
/// // Stands in for a call to an embedding model.
/// let embed = async |text: &str| -> Result<Vec<f32>, Error> {
///     Ok(vec![text.len() as f32, 1.0])
/// };
///
/// let cases = [Case::new("meeting", "When is the meeting?").with_expected("On Tuesday.")];
/// let subject = async |_: &&str| Ok("It moved to Tuesday.");
///
/// let eval = Eval::new(cases, subject).scorer(Semantic::new(embed, 0.85));
/// ```
pub struct Semantic<M> {
    embed: M,
    threshold: f64,
    cache: Mutex<HashMap<String, Arc<[f32]>>>,
}

impl<M: Embed> Semantic<M> {
    /// A scorer that embeds with `embed`, and passes a cosine similarity of at least `threshold`.
    pub fn new(embed: M, threshold: f64) -> Self {
        Self {
            embed,
            threshold,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Scores `output` against `expected`, as the scorer does, with the same cache. Use it in a
    /// [`check`](crate::Eval::check) when the expected text is part of a larger expected value.
    ///
    /// # Errors
    ///
    /// [`Error::Scorer`] when the model returns no embedding, or embeddings that can't be compared:
    /// of different lengths, all zeros, or not finite.
    pub async fn compare(&self, output: &str, expected: &str) -> Result<Score, Error> {
        let output = self.embedding(output).await?;
        let expected = self.embedding(expected).await?;
        let similarity = cosine(&output, &expected)?;
        let score = Score::new(similarity.clamp(0.0, 1.0), similarity >= self.threshold)?;
        Ok(if score.passed() {
            score
        } else {
            score.with_reason(format!(
                "cosine similarity {similarity:.3}, below {}",
                self.threshold
            ))
        })
    }

    /// How many texts the scorer has embeddings of.
    pub fn cached(&self) -> usize {
        self.lock().len()
    }

    async fn embedding(&self, text: &str) -> Result<Arc<[f32]>, Error> {
        // The lock isn't held while the model works, so other runs carry on.
        if let Some(embedding) = self.lock().get(text) {
            return Ok(Arc::clone(embedding));
        }
        let embedding: Arc<[f32]> = self.embed.embed(text).await?.into();
        self.lock().insert(text.to_owned(), Arc::clone(&embedding));
        Ok(embedding)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<[f32]>>> {
        // A panic elsewhere can't leave the map half written, so a poisoned lock is still good.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<M> fmt::Debug for Semantic<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Semantic")
            .field("threshold", &self.threshold)
            .finish_non_exhaustive()
    }
}

impl<I, O, E, M> Scorer<I, O, E> for Semantic<M>
where
    O: AsRef<str>,
    E: AsRef<str>,
    M: Embed,
{
    fn name(&self) -> &'static str {
        "semantic"
    }

    async fn score(&self, context: Context<'_, I, O, E>) -> Result<Score, Error> {
        let Context { case, output, .. } = context;
        match &case.expected {
            None => Ok(Score::fail(NO_EXPECTED)),
            Some(expected) => self.compare(output.as_ref(), expected.as_ref()).await,
        }
    }
}

/// The cosine similarity of two embeddings, from -1 to 1: 1 when they point the same way.
///
/// # Errors
///
/// [`Error::Scorer`] when they differ in length or are empty, or either is all zeros or holds a
/// value that isn't finite.
///
/// ```
/// let similarity = evaluate::cosine(&[1.0, 0.0], &[1.0, 1.0])?;
/// assert!((similarity - 0.5_f64.sqrt()).abs() < 1e-12);
/// # Ok::<(), evaluate::Error>(())
/// ```
pub fn cosine(a: &[f32], b: &[f32]) -> Result<f64, Error> {
    if a.len() != b.len() || a.is_empty() {
        return Err(Error::scorer(format!(
            "embeddings of {} and {} numbers can't be compared",
            a.len(),
            b.len()
        )));
    }
    if !a.iter().chain(b).all(|value| value.is_finite()) {
        return Err(Error::scorer(
            "an embedding holds a value that isn't finite",
        ));
    }
    let (mut dot, mut a_squared, mut b_squared) = (0.0, 0.0, 0.0);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        dot += x * y;
        a_squared += x * x;
        b_squared += y * y;
    }
    if a_squared == 0.0 || b_squared == 0.0 {
        return Err(Error::scorer("an embedding is all zeros"));
    }
    Ok((dot / (a_squared.sqrt() * b_squared.sqrt())).clamp(-1.0, 1.0))
}
