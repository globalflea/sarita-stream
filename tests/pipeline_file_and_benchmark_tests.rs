// Copyright (c) 2026 the Sarita project authors

//! Integration tests for file-based NDJSON I/O, throughput benchmarks, and transactional buffering.

use sarita_stream::pipeline::sink::BoxFuture;
use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

#[tokio::test]
async fn test_file_based_ndjson_ingress_and_egress() {
    let temp_dir = std::env::temp_dir().join(format!("pipeline_test_{}", uuid_simple()));
    tokio::fs::create_dir_all(&temp_dir)
        .await
        .expect("temp dir created");

    let input_path = temp_dir.join("input.ndjson");
    let output_path = temp_dir.join("output.ndjson");

    let raw_ndjson = "{\"id\":\"1\",\"sensor\":\"A1\",\"val\":10.5}\n{\"id\":\"2\",\"sensor\":\"A2\",\"val\":85.0}\n{\"id\":\"3\",\"sensor\":\"A3\",\"val\":120.0}\n";
    tokio::fs::write(&input_path, raw_ndjson)
        .await
        .expect("input ndjson written");

    let file_source =
        JsonLineFileSource::new("file_source", &input_path, "FileStream", "FILE_RECORD");
    let file_sink = Arc::new(JsonLineFileSink::new("file_sink", &output_path));

    let mut pipeline = StreamPipelineBuilder::new()
        .add_stage("FileIngress", EventStream::default())
        .add_stage("FileEgress", EventStream::default())
        .pipe_with_transform("FileIngress", "FileEgress", |event| {
            if event.double("val").unwrap_or(0.0) >= 50.0 {
                Some(event.enriching(&[("transformed", FactValue::Boolean(true))], true))
            } else {
                None
            }
        })
        .add_source(file_source, "FileIngress", None, DeadLetterPolicy::Drop)
        .add_sink(file_sink.clone(), "FileEgress", None)
        .build()
        .expect("pipeline builds successfully");

    pipeline.start().await.expect("pipeline starts");
    tokio::time::sleep(Duration::from_millis(200)).await;
    pipeline.stop().await.expect("pipeline stops");

    let output_content = tokio::fs::read_to_string(&output_path)
        .await
        .expect("output file read");
    let output_lines: Vec<&str> = output_content.lines().filter(|l| !l.is_empty()).collect();

    // Only events 2 and 3 had val >= 50.0
    assert_eq!(output_lines.len(), 2);
    assert!(output_content.contains("transformed"));

    let _ = tokio::fs::remove_dir_all(&temp_dir).await;
}

#[tokio::test]
async fn test_high_throughput_pipeline_benchmark() {
    let total_count = 10_000;
    let generator = GeneratorSource::new("bench_gen", Some(total_count), Duration::ZERO, |index| {
        let mut payload = HashMap::new();
        let seq = i64::try_from(index).unwrap_or_default();
        payload.insert("seq".into(), FactValue::Integer(seq));
        #[allow(clippy::cast_precision_loss)]
        payload.insert("price".into(), FactValue::Real(100.0 + (index % 50) as f64));
        RuleEvent::new(
            format!("bench-{index}"),
            "BenchStream",
            "BENCH_TICK",
            SystemTime::now(),
            payload,
        )
    });

    let sink = Arc::new(InMemoryEventSink::new("bench_sink"));

    let mut pipeline = StreamPipelineBuilder::new()
        .add_stage("Ingress", EventStream::default())
        .add_stage("Egress", EventStream::default())
        .pipe_with_transform("Ingress", "Egress", |event| {
            Some(event.enriching(&[("validated", FactValue::Boolean(true))], true))
        })
        .add_source(generator, "Ingress", None, DeadLetterPolicy::Drop)
        .add_sink(sink.clone(), "Egress", None)
        .build()
        .expect("pipeline builds successfully");

    let start_time = Instant::now();
    pipeline.start().await.expect("pipeline starts");

    // Wait until all 10,000 events are processed or 5s timeout
    while sink.get_events().len() < total_count {
        tokio::time::sleep(Duration::from_millis(10)).await;
        if start_time.elapsed() > Duration::from_secs(5) {
            break;
        }
    }
    let elapsed = start_time.elapsed();
    pipeline.stop().await.expect("pipeline stops");

    let loaded_count = sink.get_events().len();
    assert_eq!(loaded_count, total_count);

    #[allow(clippy::cast_precision_loss)]
    let events_per_sec = (loaded_count as f64) / elapsed.as_secs_f64();
    println!(
        "🚀 Pipeline Streaming ETL Throughput: {:.1} events/sec ({loaded_count} events in {:.4}s)",
        events_per_sec,
        elapsed.as_secs_f64()
    );
    assert!(events_per_sec > 25_000.0);
}

#[tokio::test]
async fn test_backpressure_drop_oldest_and_drop_latest() {
    let raw_sink = Arc::new(InMemoryEventSink::new("raw"));
    let policy_oldest = SinkBatchPolicy::new(
        20, // Max batch size 20 (does not auto-flush on 5 events)
        Duration::from_secs(10),
        5, // Max buffer 5
        BackpressureStrategy::DropOldest,
    )
    .expect("valid policy");

    let buffered = BufferedStreamSink::new(None, raw_sink.clone(), policy_oldest);

    // Push 8 events (0..8) into buffer of max 5 with DropOldest
    for i in 0..8 {
        let mut p = HashMap::new();
        p.insert("num".into(), FactValue::Integer(i));
        let event = RuleEvent::new(format!("e{i}"), "s", "T", SystemTime::now(), p);
        buffered.write(event).await.expect("write succeeded");
    }

    // Buffer count should be exactly 5 (oldest 3 were dropped: 0, 1, 2)
    assert_eq!(buffered.buffered_count().await, 5);

    buffered.flush().await.expect("flush succeeded");
    let events = raw_sink.get_events();
    assert_eq!(events.len(), 5);
    // The surviving events are 3, 4, 5, 6, 7
    assert_eq!(events[0].int("num"), Some(3));
    assert_eq!(events[4].int("num"), Some(7));

    // Test DropLatest
    let raw_sink_latest = Arc::new(InMemoryEventSink::new("raw_latest"));
    let policy_latest = SinkBatchPolicy::new(
        20,
        Duration::from_secs(10),
        3, // Max buffer 3
        BackpressureStrategy::DropLatest,
    )
    .expect("valid policy");

    let buffered_latest = BufferedStreamSink::new(None, raw_sink_latest.clone(), policy_latest);
    for i in 0..6 {
        let mut p = HashMap::new();
        p.insert("num".into(), FactValue::Integer(i));
        let event = RuleEvent::new(format!("e{i}"), "s", "T", SystemTime::now(), p);
        buffered_latest.write(event).await.expect("write succeeded");
    }

    assert_eq!(buffered_latest.buffered_count().await, 3);
    buffered_latest.flush().await.expect("flush succeeded");
    let events_latest = raw_sink_latest.get_events();
    assert_eq!(events_latest.len(), 3);
    // Surviving events are the first 3 (0, 1, 2); 3, 4, 5 were dropped
    assert_eq!(events_latest[0].int("num"), Some(0));
    assert_eq!(events_latest[2].int("num"), Some(2));
}

struct FailingSink {
    fail: Arc<AtomicBool>,
}

impl StreamSink for FailingSink {
    fn sink_id(&self) -> &'static str {
        "failing_sink"
    }

    fn write_batch<'a>(&'a self, _events: &'a [RuleEvent]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if self.fail.load(Ordering::Acquire) {
                Err(StreamError::EvaluationError("Disk full / I/O error".into()))
            } else {
                Ok(())
            }
        })
    }
}

#[tokio::test]
async fn test_transactional_buffer_retention_on_sink_error() {
    let fail_flag = Arc::new(AtomicBool::new(true));
    let failing_sink = Arc::new(FailingSink {
        fail: fail_flag.clone(),
    });

    let policy = SinkBatchPolicy::new(5, Duration::from_secs(10), 20, BackpressureStrategy::Wait)
        .expect("valid policy");
    let buffered = BufferedStreamSink::new(None, failing_sink, policy);

    // Write 4 events
    for i in 0..4 {
        let event = RuleEvent::new(format!("e{i}"), "s", "T", SystemTime::now(), HashMap::new());
        buffered.write(event).await.expect("write succeeds");
    }

    assert_eq!(buffered.buffered_count().await, 4);

    // Calling flush should fail because sink fails
    let flush_res = buffered.flush().await;
    assert!(flush_res.is_err());

    // Buffer must NOT be cleared when write fails!
    assert_eq!(buffered.buffered_count().await, 4);

    // Now un-fail sink and retry flush
    fail_flag.store(false, Ordering::Release);
    assert!(buffered.flush().await.is_ok());
    assert_eq!(buffered.buffered_count().await, 0);
}

fn uuid_simple() -> String {
    use std::time::SystemTime;
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{nanos:x}")
}
