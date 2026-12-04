//! Work off the UI thread: on a thread natively, on the page's event loop on the web, where there
//! are no threads. The rest of the viewer never starts a thread itself.
//!
//! Each job ends with one result, polled by the UI once per frame; a job that panics ends with an
//! error instead (natively: on the web a panic stops the app).

use std::future::Future;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Sent between threads natively; anything on the web
#[cfg(not(target_arch = "wasm32"))]
pub trait MaybeSend: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send> MaybeSend for T {}
#[cfg(target_arch = "wasm32")]
pub trait MaybeSend {}
#[cfg(target_arch = "wasm32")]
impl<T> MaybeSend for T {}

/// How a job ended: its output, or why it failed
pub type Ended<T> = Result<T, String>;

pub struct Jobs<T> {
    sender: Sender<Ended<T>>,
    receiver: Receiver<Ended<T>>,
    ctx: egui::Context,
    running: usize,
}

impl<T: MaybeSend + 'static> Jobs<T> {
    pub fn new(ctx: &egui::Context) -> Self {
        let (sender, receiver) = channel();
        Jobs {
            sender,
            receiver,
            ctx: ctx.clone(),
            running: 0,
        }
    }

    /// Whether a job is running
    pub fn is_busy(&self) -> bool {
        self.running > 0
    }

    /// Runs `future` off the UI thread; its output comes back through [`Jobs::poll`]
    pub fn spawn<F>(&mut self, future: F)
    where
        F: Future<Output = T> + MaybeSend + 'static,
    {
        self.running += 1;
        let sender = self.sender.clone();
        let ctx = self.ctx.clone();
        let end = move |ended: Ended<T>| {
            // The receiver only goes away with the app
            let _ = sender.send(ended);
            ctx.request_repaint();
        };

        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::panic::{catch_unwind, AssertUnwindSafe};

            let end_on_error = end.clone();
            #[expect(
                clippy::disallowed_methods,
                reason = "the one place that starts threads"
            )]
            let started = std::thread::Builder::new()
                .name("viewer-job".into())
                .spawn(move || {
                    let ended = catch_unwind(AssertUnwindSafe(|| pollster::block_on(future)))
                        .map_err(|panic| panic_message(panic.as_ref()));
                    end(ended);
                });
            if let Err(error) = started {
                end_on_error(Err(format!("could not start a thread: {error}")));
            }
        }

        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move { end(Ok(future.await)) });
    }

    /// The jobs that ended since the last poll
    pub fn poll(&mut self) -> Vec<Ended<T>> {
        let ended: Vec<_> = self.receiver.try_iter().collect();
        self.running -= ended.len();
        ended
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    let message = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown cause");
    format!("the job failed: {message}")
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn wait<T: MaybeSend + 'static>(jobs: &mut Jobs<T>) -> Vec<Ended<T>> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut ended = Vec::new();
        while jobs.is_busy() {
            assert!(Instant::now() < deadline, "jobs did not end");
            ended.extend(jobs.poll());
            std::thread::yield_now();
        }
        ended
    }

    #[test]
    fn a_job_ends_with_its_output() {
        let mut jobs = Jobs::new(&egui::Context::default());
        jobs.spawn(async { 40 + 2 });
        assert_eq!(wait(&mut jobs), vec![Ok(42)]);
        assert!(!jobs.is_busy());
    }

    #[test]
    fn a_panic_ends_the_job_with_an_error() {
        let mut jobs: Jobs<u8> = Jobs::new(&egui::Context::default());
        jobs.spawn(async { panic!("boom") });
        let ended = wait(&mut jobs);
        assert_eq!(ended.len(), 1);
        assert!(ended[0].as_ref().unwrap_err().contains("boom"));
    }
}
