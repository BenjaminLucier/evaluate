//! Text clean-up to apply before comparing, for scorers that should overlook small differences.
//!
//! [`ExactMatch`](crate::ExactMatch) and [`Contains`](crate::Contains) compare text as it is. To
//! overlook case, punctuation or spacing, apply these to both sides in a check. [`squad`] is the
//! clean-up of SQuAD's official script, so scores match papers that report it.
//!
//! ```
//! use evaluate::{Case, Eval, Score, normalize};
//!
//! let cases = [Case::new("france", "What is the capital of France?").with_expected("Paris")];
//! let subject = async |_: &&str| Ok("The city of PARIS.");
//!
//! let eval = Eval::new(cases, subject).check("exact_match_squad", |run| {
//!     let Some(expected) = run.case.expected else {
//!         return Score::fail("the case has no expected value");
//!     };
//!     let (output, expected) = (normalize::squad(run.output), normalize::squad(expected));
//!     if output == expected {
//!         Score::pass()
//!     } else {
//!         Score::fail(format!("{output:?} is not {expected:?}"))
//!     }
//! });
//! ```

/// The text in lower case, by Unicode's rules.
///
/// ```
/// assert_eq!(evaluate::normalize::lowercase("Paris, ÉTÉ"), "paris, été");
/// ```
pub fn lowercase(text: &str) -> String {
    text.to_lowercase()
}

/// The text without ASCII punctuation, such as `.`, `,`, `'` and `-`, as SQuAD's script removes
/// it. Other characters, including letters with accents and punctuation outside ASCII, stay.
///
/// ```
/// assert_eq!(evaluate::normalize::without_punctuation("Saint-Étienne's."), "SaintÉtiennes");
/// ```
pub fn without_punctuation(text: &str) -> String {
    text.chars().filter(|c| !c.is_ascii_punctuation()).collect()
}

/// The text without the English articles "a", "an" and "the" as whole words, in lower case only:
/// each is replaced by a space. Lower the case first to remove "The" too.
///
/// ```
/// use evaluate::normalize::without_articles;
///
/// assert_eq!(without_articles("the theory of an atom"), "  theory of   atom");
/// assert_eq!(without_articles("The end"), "The end");
/// ```
pub fn without_articles(text: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let end = if word(c) {
            rest.find(|c: char| !word(c)).unwrap_or(rest.len())
        } else {
            c.len_utf8()
        };
        let (piece, after) = rest.split_at(end);
        match piece {
            "a" | "an" | "the" => result.push(' '),
            _ => result.push_str(piece),
        }
        rest = after;
    }
    result
}

/// The text's words with one space between each, and none at the start or end.
///
/// ```
/// assert_eq!(evaluate::normalize::collapse_whitespace("  New\n York  "), "New York");
/// ```
pub fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// SQuAD's clean-up, in its order: lower case, no punctuation, no articles, single spaces.
///
/// ```
/// assert_eq!(evaluate::normalize::squad("The  Eiffel Tower!"), "eiffel tower");
/// ```
pub fn squad(text: &str) -> String {
    collapse_whitespace(&without_articles(&without_punctuation(&lowercase(text))))
}
