use crate::Error;

/// A scorer's verdict on one output: a value from 0 to 1, whether that passes, and why.
///
/// ```
/// use evaluate::Score;
///
/// let score = Score::new(0.7, true)?.with_reason("right answer, too long");
///
/// assert!(score.passed());
/// assert_eq!(score.reason(), Some("right answer, too long"));
/// # Ok::<(), evaluate::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    value: f64,
    passed: bool,
    reason: Option<String>,
}

impl Score {
    /// A score with a value of its own. The scorer decides what passes.
    ///
    /// # Errors
    ///
    /// [`Error::ScoreOutOfRange`] if `value` is NaN or outside `0.0..=1.0`.
    pub fn new(value: f64, passed: bool) -> Result<Self, Error> {
        if !(0.0..=1.0).contains(&value) {
            return Err(Error::ScoreOutOfRange(value));
        }
        Ok(Self {
            value,
            passed,
            reason: None,
        })
    }

    /// A score whose value the crate worked out, and knows to be from 0 to 1.
    pub(crate) fn measured(value: f64, passed: bool) -> Self {
        debug_assert!((0.0..=1.0).contains(&value), "{value} is not from 0 to 1");
        Self {
            value,
            passed,
            reason: None,
        }
    }

    /// A pass, worth 1.
    pub fn pass() -> Self {
        Self {
            value: 1.0,
            passed: true,
            reason: None,
        }
    }

    /// A fail, worth 0, and why.
    pub fn fail(reason: impl Into<String>) -> Self {
        Self {
            value: 0.0,
            passed: false,
            reason: Some(reason.into()),
        }
    }

    /// Sets the reason.
    #[must_use]
    pub fn with_reason(mut self, reason: impl Into<String>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// How good the output is, from 0 to 1.
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Whether the output is good enough.
    pub fn passed(&self) -> bool {
        self.passed
    }

    /// Why the output got this score, if the scorer said.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

/// `true` is a pass, worth 1. `false` is a fail, worth 0, without a reason.
impl From<bool> for Score {
    fn from(passed: bool) -> Self {
        Self {
            value: if passed { 1.0 } else { 0.0 },
            passed,
            reason: None,
        }
    }
}
