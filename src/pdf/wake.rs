//! A one-shot async wake-up the engine thread can fire at a window.

use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Waker},
};

/// Any number of [`WakeSignal::notify`] calls before the next wait count as one.
pub struct WakeSignal {
    notified: AtomicBool,
    waker: Mutex<Option<Waker>>,
}

impl WakeSignal {
    pub(super) fn new() -> Arc<Self> {
        Arc::new(Self { notified: AtomicBool::new(false), waker: Mutex::new(None) })
    }

    pub(super) fn notify(&self) {
        self.notified.store(true, Ordering::Release);
        if let Some(waker) = self.waker.lock().unwrap().take() {
            waker.wake();
        }
    }

    pub fn wait(self: &Arc<Self>) -> WaitFuture {
        WaitFuture { signal: Arc::clone(self) }
    }
}

pub struct WaitFuture {
    signal: Arc<WakeSignal>,
}

impl Future for WaitFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if self.signal.notified.swap(false, Ordering::AcqRel) {
            return Poll::Ready(());
        }
        *self.signal.waker.lock().unwrap() = Some(cx.waker().clone());
        if self.signal.notified.swap(false, Ordering::AcqRel) {
            *self.signal.waker.lock().unwrap() = None;
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}
