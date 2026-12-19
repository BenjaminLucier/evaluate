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
    /// Cases that tend to pass or fail together share a group: questions about one document, turns
    /// of one conversation, rewordings of one task. The report's interval and the comparison's test
    /// then count each group once instead of each case, since such cases tell less than as many
    /// unrelated ones. `None` is a group of its own.
    pub group: Option<String>,
    /// What the case's content was when it ran, such as a hash of its input or of a file the
    /// subject reads. [Resuming](crate::Eval::resume) runs a case again when its version differs
    /// from its earlier run's, so an eval over edited cases redoes only those. `None` is a version
    /// too.
    pub version: Option<String>,
}

impl<I, E> Case<I, E> {
    /// A case with no expected value, no tags and no group.
    pub fn new(id: impl Into<String>, input: I) -> Self {
        Self {
            id: id.into(),
            input,
            expected: None,
            tags: Vec::new(),
            group: None,
            version: None,
        }
    }

    /// Sets the expected value.
    #[must_use]
    pub fn with_expected(mut self, expected: E) -> Self {
        self.expected = Some(expected);
        self
    }

    /// Puts the case in a [group](Self::group) with other cases.
    #[must_use]
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Sets the [version](Self::version). Use a hash that stays the same from one build to the
    /// next, such as SHA-256: the standard library's `DefaultHasher` can change between Rust
    /// releases, and a changed version reruns the case.
    ///
    /// ```
    /// use evaluate::Case;
    ///
    /// // The subject reads the lesson from the file; the version is a hash of its text.
    /// let case = Case::<&str>::new("vectors", "lessons/vectors.md").with_version("9f2c1e07");
    /// assert_eq!(case.version.as_deref(), Some("9f2c1e07"));
    /// ```
    #[must_use]
    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// Adds a tag.
    #[must_use]
    pub fn with_tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }
}
