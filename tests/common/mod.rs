#![allow(dead_code, reason = "each test binary uses some of these")]

use std::pin::pin;
use std::task::{Context, Poll, Waker};

/// Polls `future` until it is done. Nothing in these tests waits, so a busy loop is enough.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
    }
}
