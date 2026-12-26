//! Blocking HTTP client, worker pool, and secret handling.
//!
//! This crate knows nothing about pipeline stages. The `http` stage (and later
//! `mcp` and `llm`) use it to talk to the network from a worker thread.

mod client;
mod secret;
mod worker;

pub use client::{
    header_is_sensitive, send_with_retry, send_with_retry_budget, CallBudget, Client, Header,
    HeaderValue, HttpError, HttpRequest, HttpResponse, Method,
};
pub use secret::{Redactor, Secret};
pub use worker::{Job, JobResult, Worker};

#[cfg(any(test, feature = "mock-server"))]
pub mod mock;
