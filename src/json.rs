use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::scorers::Names;
use crate::{Case, Error, Outcome, Report, Run, Score};

/// A line of a dataset.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedCase<I, E> {
    id: String,
    input: I,
    expected: Option<E>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    version: Option<String>,
}

/// The format of saved reports and runs. Goes up when an older `read_json` couldn't read a newer
/// report, or the other way round.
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
    // Reports from before 0.0.11 have no metrics or tags.
    #[serde(default = "Vec::new")]
    metrics: Vec<S>,
    runs: Vec<SavedRun<S, O>>,
}

/// A line of a log: a run with the names that its report would have.
#[derive(Serialize, Deserialize)]
struct LoggedRun<S, O> {
    version: u32,
    scorers: Vec<S>,
    metrics: Vec<S>,
    run: SavedRun<S, O>,
}

#[derive(Serialize, Deserialize)]
struct SavedRun<S, O> {
    case_id: S,
    #[serde(default = "Vec::new")]
    tags: Vec<S>,
    // Reports from before 0.0.18 have no groups.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    group: Option<S>,
    // Reports from before 0.0.25 have no case versions.
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    case_version: Option<S>,
    trial: usize,
    duration: Duration,
    output: SavedOutput<S, O>,
    outcomes: Vec<SavedOutcome<S>>,
    #[serde(default)]
    metrics: Vec<Option<f64>>,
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
    /// `expected`, `tags`, `group` and `version`. Blank lines are skipped.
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
                    group: case.group,
                    version: case.version,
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
            scorers: texts(&self.names().scorers),
            metrics: texts(&self.names().metrics),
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
    /// [`Error::DuplicateScorerName`] or [`Error::DuplicateMetricName`] if two share a name.
    pub fn read_json(reader: impl Read) -> Result<Self, Error> {
        let bytes = read(reader)?;
        let version = serde_json::from_slice(&bytes).map_err(json)?;
        check_version("report", &version).map_err(json)?;

        let saved: SavedReport<String, O> = serde_json::from_slice(&bytes).map_err(json)?;
        let names = Names {
            scorers: saved.scorers,
            metrics: saved.metrics,
        };
        let mut report = Self::new(names, saved.metadata)?;
        let names = Arc::clone(report.names());
        let mut finished = HashSet::new();
        for run in saved.runs {
            let run = load_run(run, &names)?;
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

#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
impl<O: Serialize> Run<O> {
    /// Adds the run to a log, for [`read_jsonl`](Self::read_jsonl) and then
    /// [`Eval::resume`](crate::Eval::resume), which has an example.
    ///
    /// Writes a line break and then the run on one line, all in one go, and flushes. The line break
    /// comes first so that a line cut short by a crash can't spoil the next one.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `writer` fails or the output can't be written as JSON.
    pub fn write_jsonl(&self, mut writer: impl Write) -> Result<(), Error> {
        let logged = LoggedRun {
            version: VERSION,
            scorers: texts(&self.names.scorers),
            metrics: texts(&self.names.metrics),
            run: save_run(self),
        };
        let mut bytes = vec![b'\n'];
        serde_json::to_writer(&mut bytes, &logged).map_err(json)?;
        writer.write_all(&bytes).map_err(json)?;
        writer.flush().map_err(json)
    }
}

#[cfg_attr(docsrs, doc(cfg(feature = "json")))]
impl<O: DeserializeOwned> Run<O> {
    /// Reads the runs that [`write_jsonl`](Self::write_jsonl) added to a log, in order. An empty
    /// log has none.
    ///
    /// A line that stops halfway is skipped, since that is what a crash leaves behind.
    ///
    /// # Errors
    ///
    /// [`Error::Json`] if `reader` fails or a line isn't a run with an output of type `O`. Its
    /// cause says which line. [`Error::ScoreOutOfRange`] if a score isn't between 0 and 1.
    /// [`Error::DuplicateScorerName`] or [`Error::DuplicateMetricName`] if two share a name.
    pub fn read_jsonl(reader: impl Read) -> Result<Vec<Self>, Error> {
        let mut runs = Vec::new();
        for (i, line) in read(reader)?.split(|byte| *byte == b'\n').enumerate() {
            let on_line = |cause: String| json(format!("line {}: {cause}", i + 1));
            // This reads the whole line, so it finds out first if the end is missing.
            let version = match serde_json::from_slice(line) {
                Ok(version) => version,
                Err(error) if error.is_eof() => continue,
                Err(error) => return Err(on_line(error.to_string())),
            };
            check_version("run", &version).map_err(on_line)?;
            let logged: LoggedRun<String, O> =
                serde_json::from_slice(line).map_err(|error| on_line(error.to_string()))?;
            let names = Names {
                scorers: logged.scorers,
                metrics: logged.metrics,
            };
            names.check()?;
            runs.push(load_run(logged.run, &Arc::new(names))?);
        }
        Ok(runs)
    }
}

fn check_version(what: &str, saved: &SavedVersion) -> Result<(), String> {
    let found = match saved.version {
        Some(VERSION) => return Ok(()),
        Some(version) => format!("version {version}"),
        None => "no version".to_owned(),
    };
    Err(format!(
        "the {what} has {found}, and this release of evaluate reads version {VERSION}"
    ))
}

fn none<S>() -> Option<S> {
    None
}

fn texts(texts: &[String]) -> Vec<&str> {
    texts.iter().map(String::as_str).collect()
}

fn save_run<O>(run: &Run<O>) -> SavedRun<&str, &O> {
    SavedRun {
        case_id: run.case_id(),
        tags: texts(run.tags()),
        group: run.group(),
        case_version: run.version(),
        trial: run.trial(),
        duration: run.duration(),
        output: match run.output() {
            Ok(output) => SavedOutput::Ok(output),
            Err(error) => SavedOutput::Error(error),
        },
        outcomes: run.outcomes().iter().map(save_outcome).collect(),
        metrics: run.metrics().to_vec(),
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

fn load_run<O>(run: SavedRun<String, O>, names: &Arc<Names>) -> Result<Run<O>, Error> {
    for (found, what, expected, of) in [
        (
            run.outcomes.len(),
            "outcomes",
            names.scorers.len(),
            "scorers",
        ),
        (run.metrics.len(), "values", names.metrics.len(), "metrics"),
    ] {
        if found != expected {
            return Err(json(format!(
                "trial {} of case {:?} has {found} {what} for {expected} {of}",
                run.trial, run.case_id
            )));
        }
    }
    let outcomes = run.outcomes.into_iter().map(load_outcome);
    Ok(Run {
        names: Arc::clone(names),
        case_id: run.case_id,
        tags: run.tags,
        group: run.group,
        version: run.case_version,
        trial: run.trial,
        duration: run.duration,
        output: match run.output {
            SavedOutput::Ok(output) => Ok(output),
            SavedOutput::Error(error) => Err(error),
        },
        outcomes: outcomes.collect::<Result<_, _>>()?,
        metrics: run.metrics,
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
