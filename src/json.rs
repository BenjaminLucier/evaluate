use std::io::{Read, Write};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Case, Error, Report, Run, Score, ScorerReport};

/// A line of a dataset.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCase<I, E> {
    id: String,
    input: I,
    expected: Option<E>,
    #[serde(default)]
    tags: Vec<String>,
}

// A saved report. `S` is the type of its text: `&str` to write one, `String` to read one. The
// totals aren't saved; reading a report adds its runs up again.

#[derive(Serialize, Deserialize)]
struct SavedReport<S, O> {
    scorers: Vec<S>,
    runs: Vec<SavedRun<S, O>>,
}

#[derive(Serialize, Deserialize)]
struct SavedRun<S, O> {
    case_id: S,
    trial: usize,
    duration: Duration,
    result: Outcome<S, Scored<S, O>>,
}

#[derive(Serialize, Deserialize)]
struct Scored<S, O> {
    output: O,
    scores: Vec<Outcome<S, SavedScore<S>>>,
}

#[derive(Serialize, Deserialize)]
struct SavedScore<S> {
    value: f64,
    passed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<S>,
}

/// A `Result` that is written as `{"ok": ..}` or `{"error": ".."}`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Outcome<S, T> {
    Ok(T),
    Error(S),
}

impl<'a, T> Outcome<&'a str, T> {
    fn new<U>(result: Result<U, &'a str>, ok: impl FnOnce(U) -> T) -> Self {
        match result {
            Ok(value) => Self::Ok(ok(value)),
            Err(error) => Self::Error(error),
        }
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
impl<I: DeserializeOwned, E: DeserializeOwned> Case<I, E> {
    /// Reads cases from JSONL: one JSON object per line, with an `id`, an `input` and optionally
    /// `expected` and `tags`. Blank lines are skipped.
    ///
    /// Reads everything before parsing, so a [`File`](std::fs::File) needs no buffering.
    ///
    /// ```
    /// use evaluate::Case;
    ///
    /// // Or `std::fs::File::open("capitals.jsonl")?`.
    /// let file = r#"
    /// {"id": "france", "input": "What is the capital of France?", "expected": "Paris"}
    /// {"id": "poem", "input": "Write a poem about Paris.", "tags": ["creative"]}
    /// "#;
    ///
    /// let cases = Case::<String, String>::read_jsonl(file.as_bytes())?;
    ///
    /// assert_eq!(cases[0].expected.as_deref(), Some("Paris"));
    /// assert_eq!(cases[1].tags, ["creative"]);
    /// # Ok::<(), evaluate::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `reader` fails or a line isn't a case. A field with any other name is
    /// refused, so a misspelt `expected` can't go unnoticed. The cause says which line it was.
    pub fn read_jsonl(reader: impl Read) -> Result<Vec<Self>, Error> {
        // One stream over all the lines, so an error's line number is the file's.
        serde_json::Deserializer::from_slice(&read(reader)?)
            .into_iter()
            .map(|case| {
                let case: SavedCase<I, E> = case.map_err(json)?;
                Ok(Self {
                    id: case.id,
                    input: case.input,
                    expected: case.expected,
                    tags: case.tags,
                })
            })
            .collect()
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
impl<O: Serialize> Report<O> {
    /// Writes the report as JSON, with every run and its output, for
    /// [`read_json`](Self::read_json) to read.
    ///
    /// Writes in one go and flushes, so a [`File`](std::fs::File) needs no buffering.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `writer` fails or an output can't be written as JSON.
    pub fn write_json(&self, mut writer: impl Write) -> Result<(), Error> {
        let saved = SavedReport {
            scorers: self.scorers().iter().map(ScorerReport::name).collect(),
            runs: self.runs().iter().map(save_run).collect(),
        };
        let mut bytes = serde_json::to_vec_pretty(&saved).map_err(json)?;
        bytes.push(b'\n');
        writer.write_all(&bytes).map_err(json)?;
        writer.flush().map_err(json)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
impl<O: DeserializeOwned> Report<O> {
    /// Reads a report that [`write_json`](Self::write_json) wrote.
    ///
    /// While the crate is `0.0.x`, a release may change the format.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `reader` fails or the JSON isn't a report with outputs of type `O`.
    /// [`Error::ScoreOutOfRange`] if a score isn't between 0 and 1.
    /// [`Error::DuplicateScorerName`] if two scorers share a name.
    pub fn read_json(reader: impl Read) -> Result<Self, Error> {
        let saved: SavedReport<String, O> = serde_json::from_slice(&read(reader)?).map_err(json)?;
        let scorers = saved.scorers.len();
        let mut report = Self::new(saved.scorers)?;
        for run in saved.runs {
            report.record(load_run(run, scorers)?);
        }
        Ok(report)
    }
}

fn save_run<O>(run: &Run<O>) -> SavedRun<&str, &O> {
    SavedRun {
        case_id: run.case_id(),
        trial: run.trial(),
        duration: run.duration(),
        result: Outcome::new(run.output(), |output| Scored {
            output,
            scores: run
                .scores()
                .iter()
                .map(|score| {
                    Outcome::new(score.as_ref().map_err(String::as_str), |score| SavedScore {
                        value: score.value(),
                        passed: score.passed(),
                        reason: score.reason(),
                    })
                })
                .collect(),
        }),
    }
}

fn load_run<O>(run: SavedRun<String, O>, scorers: usize) -> Result<Run<O>, Error> {
    let result = match run.result {
        Outcome::Ok(scored) => {
            let count = scored.scores.len();
            if count != scorers {
                return Err(json(format!(
                    "trial {} of case {:?} has {count} scores for {scorers} scorers",
                    run.trial, run.case_id
                )));
            }
            let loaded = scored.scores.into_iter().map(load_score);
            Ok((scored.output, loaded.collect::<Result<_, _>>()?))
        }
        Outcome::Error(error) => Err(error),
    };
    Ok(Run::new(run.case_id, run.trial, run.duration, result))
}

fn load_score(score: Outcome<String, SavedScore<String>>) -> Result<Result<Score, String>, Error> {
    Ok(match score {
        Outcome::Ok(saved) => {
            let score = Score::new(saved.value, saved.passed)?;
            Ok(match saved.reason {
                Some(reason) => score.with_reason(reason),
                None => score,
            })
        }
        Outcome::Error(error) => Err(error),
    })
}

fn read(mut reader: impl Read) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(json)?;
    Ok(bytes)
}

fn json(cause: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
    Error::Json(cause.into())
}
