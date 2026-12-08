use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Case, Error, Outcome, Report, Run, Score, ScorerReport};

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

/// The format of saved reports. Goes up when an older `read_json` couldn't read a newer report, or
/// the other way round.
const VERSION: u32 = 1;

/// Reads just the version, whatever the rest looks like.
#[derive(Deserialize)]
struct SavedVersion {
    version: Option<u32>,
}

// A saved report. `S` is the type of its text: `&str` to write one, `String` to read one. The
// totals aren't saved; reading a report adds its runs up again.

#[derive(Serialize, Deserialize)]
struct SavedReport<S, O> {
    version: u32,
    metadata: BTreeMap<String, String>,
    scorers: Vec<S>,
    runs: Vec<SavedRun<S, O>>,
}

#[derive(Serialize, Deserialize)]
struct SavedRun<S, O> {
    case_id: S,
    trial: usize,
    duration: Duration,
    output: SavedOutput<S, O>,
    outcomes: Vec<SavedOutcome<S>>,
}

/// Written as `{"ok": ..}` or `{"error": ".."}`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedOutput<S, O> {
    Ok(O),
    Error(S),
}

/// Written as `{"scored": {..}}`, `{"errored": ".."}` or `"skipped"`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SavedOutcome<S> {
    Scored {
        value: f64,
        passed: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<S>,
    },
    Errored(S),
    Skipped,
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
            version: VERSION,
            metadata: self.metadata().clone(),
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
    /// While the crate is `0.0.x`, a release may change the format. Reports in another format are
    /// refused, so run the eval again to replace them.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `reader` fails or the JSON isn't a report with outputs of type `O`.
    /// [`Error::ScoreOutOfRange`] if a score isn't between 0 and 1.
    /// [`Error::DuplicateScorerName`] if two scorers share a name.
    pub fn read_json(reader: impl Read) -> Result<Self, Error> {
        let bytes = read(reader)?;
        let SavedVersion { version } = serde_json::from_slice(&bytes).map_err(json)?;
        if version != Some(VERSION) {
            let found = version.map_or_else(|| "no version".to_owned(), |v| format!("version {v}"));
            return Err(json(format!(
                "the report has {found}, and this release of evaluate reads version {VERSION}"
            )));
        }

        let saved: SavedReport<String, O> = serde_json::from_slice(&bytes).map_err(json)?;
        let scorers = saved.scorers.len();
        let mut report = Self::new(saved.scorers, saved.metadata)?;
        let mut finished = HashSet::new();
        for run in saved.runs {
            let run = load_run(run)?;
            let count = run.outcomes().len();
            if count != scorers {
                return Err(json(format!(
                    "trial {} of case {:?} has {count} outcomes for {scorers} scorers",
                    run.trial(),
                    run.case_id()
                )));
            }
            if let Some(last) = report.runs().last() {
                if last.case_id() != run.case_id() {
                    finished.insert(last.case_id().to_owned());
                }
            }
            if finished.contains(run.case_id()) {
                return Err(json(format!(
                    "the runs of case {:?} are not together",
                    run.case_id()
                )));
            }
            report.record(run);
        }
        Ok(report)
    }
}

fn save_run<O>(run: &Run<O>) -> SavedRun<&str, &O> {
    SavedRun {
        case_id: run.case_id(),
        trial: run.trial(),
        duration: run.duration(),
        output: match run.output() {
            Ok(output) => SavedOutput::Ok(output),
            Err(error) => SavedOutput::Error(error),
        },
        outcomes: run.outcomes().iter().map(save_outcome).collect(),
    }
}

fn save_outcome(outcome: &Outcome) -> SavedOutcome<&str> {
    match outcome {
        Outcome::Scored(score) => SavedOutcome::Scored {
            value: score.value(),
            passed: score.passed(),
            reason: score.reason(),
        },
        Outcome::Errored(error) => SavedOutcome::Errored(error),
        Outcome::Skipped => SavedOutcome::Skipped,
    }
}

fn load_run<O>(run: SavedRun<String, O>) -> Result<Run<O>, Error> {
    let outcomes = run.outcomes.into_iter().map(load_outcome);
    Ok(Run {
        case_id: run.case_id,
        trial: run.trial,
        duration: run.duration,
        output: match run.output {
            SavedOutput::Ok(output) => Ok(output),
            SavedOutput::Error(error) => Err(error),
        },
        outcomes: outcomes.collect::<Result<_, _>>()?,
    })
}

fn load_outcome(outcome: SavedOutcome<String>) -> Result<Outcome, Error> {
    Ok(match outcome {
        SavedOutcome::Scored {
            value,
            passed,
            reason,
        } => {
            let score = Score::new(value, passed)?;
            Outcome::Scored(match reason {
                Some(reason) => score.with_reason(reason),
                None => score,
            })
        }
        SavedOutcome::Errored(error) => Outcome::Errored(error),
        SavedOutcome::Skipped => Outcome::Skipped,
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
