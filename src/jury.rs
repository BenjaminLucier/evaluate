use crate::concurrent::run_all;
use crate::judge::{split_reply, verdict_word};
use crate::{Error, Judge};

/// Several judges that vote, which makes fewer mistakes than any one of them. A jury is a
/// [`Judge`], so it works with [`Rubric`](crate::Rubric) and [`Pairwise`](crate::Pairwise).
///
/// Every judge gets the same prompt, all at once. The verdict is the last line of each reply,
/// ignoring case, punctuation and a label such as `Verdict:`, and the jury replies with the verdict
/// that more than half of its judges gave. Its reply explains how many agreed and gives their
/// reasons, then ends with the verdict. Without such a majority it returns an error, so the run counts as an error and not a
/// fail: a judge that failed counts as a vote for nothing.
///
/// Use an odd number of judges. Different models make different mistakes, so a jury of three
/// models beats asking one model three times, though that helps too. A verdict near the line can
/// flip from one asking to the next, and the majority of three flips less often:
/// `Jury::new([&judge; 3])` asks one judge three times.
///
/// ```
/// use evaluate::{Error, Jury, Rubric};
///
/// async fn ask(model: &str, prompt: &str) -> Result<String, Error> {
///     // Call the model here.
///     Ok(format!("{model} likes it.\nPASS"))
/// }
///
/// let jury = Jury::new(["model-a", "model-b", "model-c"].map(|model| {
///     async move |prompt: &str| ask(model, prompt).await
/// }));
/// let polite = Rubric::new("polite", "The answer is polite.", jury);
///
/// let judge = async |prompt: &str| ask("model-a", prompt).await;
/// let helpful = Rubric::new("helpful", "The answer says what to do next.", Jury::new([&judge; 3]));
/// ```
#[derive(Debug, Clone)]
pub struct Jury<J> {
    judges: Vec<J>,
}

impl<J: Judge> Jury<J> {
    /// A jury of `judges`.
    pub fn new(judges: impl IntoIterator<Item = J>) -> Self {
        Self {
            judges: judges.into_iter().collect(),
        }
    }
}

impl<J: Judge> Judge for Jury<J> {
    async fn ask(&self, prompt: &str) -> Result<String, Error> {
        let asks = self.judges.iter().map(|judge| judge.ask(prompt));
        let replies = run_all(asks, self.judges.len().max(1), |_| {}).await;

        // Each verdict as it was written, with the replies that gave it.
        let mut votes: Vec<(String, Vec<&str>)> = Vec::new();
        let mut failed = 0;
        for reply in &replies {
            let Ok(reply) = reply else {
                failed += 1;
                continue;
            };
            let (_, last) = split_reply(reply);
            let verdict = normalise(last);
            match votes
                .iter_mut()
                .find(|(seen, _)| normalise(seen) == verdict)
            {
                Some((_, replies)) => replies.push(reply),
                None => votes.push((last.to_owned(), vec![reply])),
            }
        }

        let judges = self.judges.len();
        let Some((verdict, replies)) = votes.iter().find(|(_, replies)| 2 * replies.len() > judges)
        else {
            let mut tally: Vec<_> = votes
                .iter()
                .map(|(verdict, replies)| format!("{} {verdict:?}", replies.len()))
                .collect();
            if failed > 0 {
                tally.push(format!("{failed} failed"));
            }
            return Err(Error::scorer(format!(
                "no majority among {judges} judges: {}",
                tally.join(", ")
            )));
        };
        let mut reply = format!("{} of {judges} judges agreed.", replies.len());
        for agreeing in replies {
            let (reason, _) = split_reply(agreeing);
            if !reason.is_empty() {
                reply.push('\n');
                reply.push_str(reason);
            }
        }
        reply.push('\n');
        reply.push_str(verdict);
        Ok(reply)
    }
}

/// A verdict without case, a label or the punctuation around it, so that `**PASS**`, `Pass.` and
/// `Verdict: pass` agree.
fn normalise(verdict: &str) -> String {
    verdict_word(verdict).to_lowercase()
}
