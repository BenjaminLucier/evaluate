/// One input to evaluate, with the answer it should lead to when there is one.
///
/// `I` is what the subject takes and `E` is what scorers compare its output with. All the cases of
/// an eval share both types. Cases that expect nothing leave `E` at `()`; name the type so the
/// compiler knows, as in `Vec<Case<&str>>`.
///
/// ```
/// use evaluate::Case;
///
/// let case = Case::new("france", "What is the capital of France?")
///     .with_expected("Paris")
///     .with_tag("geography");
///
/// assert_eq!(case.expected, Some("Paris"));
/// assert_eq!(case.tags, ["geography"]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case<I, E = ()> {
    /// Names the case in the report. No two cases of an eval can share one.
    pub id: String,
    /// What the subject is run on.
    pub input: I,
    /// What a good output looks like, for the scorers that need it.
    pub expected: Option<E>,
    /// Labels for grouping cases. The report has results [by tag](crate::Report::tagged), and
    /// [`when`](crate::when) can use them to choose which cases a scorer applies to.
    pub tags: Vec<String>,
}

impl<I, E> Case<I, E> {
    /// A case with no expected value and no tags.
    pub fn new(id: impl Into<String>, input: I) -> Self {
        Self {
            id: id.into(),
            input,
            expected: None,
            tags: Vec::new(),
        }
    }

    /// Sets the expected value.
    #[must_use]
    pub fn with_expected(mut self, expected: E) -> Self {
        self.expected = Some(expected);
        self
    }

    /// Adds a tag.
    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }
}
