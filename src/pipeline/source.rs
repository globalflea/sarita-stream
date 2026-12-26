// Copyright (c) 2026 the Sarita project authors

//! Asynchronous event producers for ingress in in-flight streaming ETL pipelines.

use super::sink::BoxFuture;
use crate::cep::RuleEvent;
use crate::error::{Result, StreamError};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;

/// Protocol defining an asynchronous, real-time event producer for `Sarita Stream` pipelines.
pub trait StreamSource: Send + Sync {
    /// Unique identifier for this source instance.
    fn source_id(&self) -> &str;

    /// Commences event production and returns an active receiver yielding incoming [`RuleEvent`]s.
    fn start(&mut self) -> BoxFuture<'_, Result<mpsc::Receiver<RuleEvent>>>;

    /// Gracefully halts event production and releases underlying resources.
    fn stop(&mut self) -> BoxFuture<'_, Result<()>>;
}

/// An in-flight streaming source that adapts an existing Tokio [`mpsc::Receiver`].
pub struct ChannelSource {
    source_id: String,
    receiver: Option<mpsc::Receiver<RuleEvent>>,
}

impl ChannelSource {
    /// Creates a new channel source wrapping an `mpsc::Receiver`.
    #[must_use]
    pub fn new(source_id: impl Into<String>, receiver: mpsc::Receiver<RuleEvent>) -> Self {
        Self {
            source_id: source_id.into(),
            receiver: Some(receiver),
        }
    }
}

impl StreamSource for ChannelSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn start(&mut self) -> BoxFuture<'_, Result<mpsc::Receiver<RuleEvent>>> {
        Box::pin(async move {
            self.receiver
                .take()
                .ok_or_else(|| StreamError::EvaluationError("ChannelSource already started".into()))
        })
    }

    fn stop(&mut self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.receiver = None;
            Ok(())
        })
    }
}

/// A synthetic event generator producing bursts or periodic ticks for testing and benchmarking.
pub struct GeneratorSource {
    source_id: String,
    event_count: Option<usize>,
    interval: Duration,
    factory: Arc<dyn Fn(usize) -> RuleEvent + Send + Sync>,
    is_running: Arc<AtomicBool>,
}

impl GeneratorSource {
    /// Creates a new generator source.
    pub fn new<F>(
        source_id: impl Into<String>,
        event_count: Option<usize>,
        interval: Duration,
        factory: F,
    ) -> Self
    where
        F: Fn(usize) -> RuleEvent + Send + Sync + 'static,
    {
        Self {
            source_id: source_id.into(),
            event_count,
            interval,
            factory: Arc::new(factory),
            is_running: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl StreamSource for GeneratorSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn start(&mut self) -> BoxFuture<'_, Result<mpsc::Receiver<RuleEvent>>> {
        Box::pin(async move {
            let (tx, rx) = mpsc::channel(1_000);
            let is_running = self.is_running.clone();
            is_running.store(true, Ordering::Release);

            let event_count = self.event_count;
            let interval = self.interval;
            let factory = self.factory.clone();

            tokio::spawn(async move {
                let mut counter = 0;
                while is_running.load(Ordering::Acquire) {
                    if let Some(limit) = event_count {
                        if counter >= limit {
                            break;
                        }
                    }

                    let event = factory(counter);
                    if tx.send(event).await.is_err() {
                        break;
                    }
                    counter += 1;

                    if interval.is_zero() {
                        tokio::task::yield_now().await;
                    } else {
                        tokio::time::sleep(interval).await;
                    }
                }
            });

            Ok(rx)
        })
    }

    fn stop(&mut self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.is_running.store(false, Ordering::Release);
            Ok(())
        })
    }
}

/// Type alias for asynchronous fetch closures used in [`PollingSource`].
pub type PollingFetcher =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<Vec<RuleEvent>>> + Send>> + Send + Sync>;

/// A periodic polling source that queries an asynchronous fetch closure and emits returned events.
pub struct PollingSource {
    source_id: String,
    interval: Duration,
    fetcher: PollingFetcher,
    is_running: Arc<AtomicBool>,
}

impl PollingSource {
    /// Creates a new polling source.
    pub fn new<F, Fut>(source_id: impl Into<String>, interval: Duration, fetcher: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Vec<RuleEvent>>> + Send + 'static,
    {
        let wrapped_fetcher: PollingFetcher = Arc::new(move || Box::pin(fetcher()));
        Self {
            source_id: source_id.into(),
            interval,
            fetcher: wrapped_fetcher,
            is_running: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl StreamSource for PollingSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn start(&mut self) -> BoxFuture<'_, Result<mpsc::Receiver<RuleEvent>>> {
        Box::pin(async move {
            let (tx, rx) = mpsc::channel(1_000);
            let is_running = self.is_running.clone();
            is_running.store(true, Ordering::Release);

            let interval = self.interval;
            let fetcher = self.fetcher.clone();

            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(interval);
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

                while is_running.load(Ordering::Acquire) {
                    ticker.tick().await;
                    if !is_running.load(Ordering::Acquire) {
                        break;
                    }
                    if let Ok(events) = fetcher().await {
                        for event in events {
                            if tx.send(event).await.is_err() {
                                return;
                            }
                        }
                    }
                }
            });

            Ok(rx)
        })
    }

    fn stop(&mut self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.is_running.store(false, Ordering::Release);
            Ok(())
        })
    }
}
