use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

/// Runs `futures` on the current task, at most `limit` at a time, and returns their outputs in the
/// order of `futures`. They start in that order too. `limit` must be at least 1.
/// `finished` sees each output as soon as it is there.
///
/// A slow future only takes up its own place: the ones after it keep starting. Every wake polls
/// everything that is running, which is cheap next to what these futures wait for.
pub(crate) async fn run_all<F: Future>(
    futures: impl Iterator<Item = F>,
    limit: usize,
    mut finished: impl FnMut(&F::Output),
) -> Vec<F::Output> {
    let mut waiting = futures.fuse();
    let mut running: Vec<(usize, Pin<Box<F>>)> = Vec::new();
    let mut outputs = Vec::new();

    poll_fn(|context| {
        // Everything in `running` before `next` has been polled and is pending.
        let mut next = 0;
        loop {
            if next == running.len() {
                if running.len() >= limit {
                    return Poll::Pending;
                }
                let Some(future) = waiting.next() else {
                    return if running.is_empty() {
                        Poll::Ready(())
                    } else {
                        Poll::Pending
                    };
                };
                running.push((outputs.len(), Box::pin(future)));
                outputs.push(None);
            }
            let (index, future) = &mut running[next];
            match future.as_mut().poll(context) {
                Poll::Ready(output) => {
                    finished(&output);
                    outputs[*index] = Some(output);
                    running.swap_remove(next);
                }
                Poll::Pending => next += 1,
            }
        }
    })
    .await;

    // Nothing is running, so every output is there.
    outputs.into_iter().flatten().collect()
}
