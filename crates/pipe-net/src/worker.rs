//! A pool of blocking HTTP workers. Results are tagged with a sequence number
//! so the stage can write them in input order.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::client::{
    send_with_retry_budget, CallBudget, Client, HttpError, HttpRequest, HttpResponse,
};
use crate::secret::Redactor;

pub struct Job {
    pub seq: u64,
    pub request: HttpRequest,
}

pub struct JobResult {
    pub seq: u64,
    pub result: Result<(HttpResponse, Redactor), HttpError>,
}

/// `parallel` background threads sharing one [`Client`].
pub struct Worker {
    job_tx: Option<Sender<Job>>,
    result_rx: Receiver<JobResult>,
    cancel: Arc<AtomicBool>,
    _handles: Vec<JoinHandle<()>>,
}

impl Worker {
    pub fn start(client: Client, parallel: usize, retry: u32) -> Self {
        Self::start_with_budget(client, parallel, retry, None)
    }

    /// Like [`start`], and retries consume [`CallBudget`] (the caller counts
    /// the first attempt of each job).
    pub fn start_with_budget(
        client: Client,
        parallel: usize,
        retry: u32,
        budget: Option<CallBudget>,
    ) -> Self {
        let parallel = parallel.max(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let (result_tx, result_rx) = mpsc::channel();
        let mut handles = Vec::with_capacity(parallel);
        for _ in 0..parallel {
            let rx = Arc::clone(&job_rx);
            let tx = result_tx.clone();
            let cancel = Arc::clone(&cancel);
            let client = client.clone();
            let budget = budget.clone();
            handles.push(thread::spawn(move || loop {
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                let job = {
                    let guard = rx.lock().expect("http worker job lock");
                    match guard.recv_timeout(Duration::from_millis(50)) {
                        Ok(job) => job,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                };
                if cancel.load(Ordering::SeqCst) {
                    break;
                }
                let result =
                    send_with_retry_budget(&client, &job.request, retry, &cancel, budget.as_ref());
                if tx
                    .send(JobResult {
                        seq: job.seq,
                        result,
                    })
                    .is_err()
                {
                    break;
                }
            }));
        }
        Self {
            job_tx: Some(job_tx),
            result_rx,
            cancel,
            _handles: handles,
        }
    }

    pub fn submit(&self, job: Job) -> Result<(), ()> {
        self.job_tx.as_ref().ok_or(())?.send(job).map_err(|_| ())
    }

    pub fn try_recv(&self) -> Option<JobResult> {
        self.result_rx.try_recv().ok()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_canceled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
        self.job_tx.take();
    }
}
