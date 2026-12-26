// Copyright (c) 2026 the Sarita project authors

//! # `Sarita Stream`
//!
//! A lightweight, high-performance Production Rule Engine and Complex Event Processing (CEP)
//! engine for modern, idiomatic Rust.
//!
//! The rule language is Grule's, and parts of the engine are ported from Grule. `Sarita Stream` enables declarative business
//! rule modeling via GRL (Grule Rule Language) with zero-cost evaluation, working memory caching,
//! and complete compile-time memory and concurrency safety.
//!
//! # Architecture Overview
//!
//! - **Model**: [`model::FactValue`] dynamic types and [`model::DataContext`] working memory facts.
//! - **AST**: [`ast::RuleEntry`], [`ast::ExpressionNode`], and [`ast::ActionNode`] condition/action representations.
//! - **Parser**: Handcrafted [`parser::GRLLexer`] and recursive descent [`parser::GRLParser`].
//! - **Engine**: [`engine::KnowledgeBase`] catalog and [`engine::RuleEngine`] inference cycle execution.
//! - **Functions**: [`functions::builtins`] standard library and user-defined functions.
//!
//! # Example
//!
//! ```rust
//! use sarita_stream::prelude::*;
//!
//! let mut context = DataContext::new();
//! context.insert("Speed", 85);
//!
//! let kb = KnowledgeBase::new();
//! let engine = RuleEngine::new();
//! engine.execute(&kb, &mut context).expect("execution should succeed");
//! ```

#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod ast;
pub mod cep;
pub mod collections;
pub mod decision_table;
pub mod engine;
pub mod error;
pub mod ffi;
pub mod functions;
#[cfg(feature = "grpc")]
pub mod grpc;
pub mod linter;
pub mod model;
pub mod parser;
#[cfg(feature = "runtime")]
pub mod pipeline;
pub mod ruleflow;
pub mod schema;
#[cfg(feature = "server")]
pub mod server;
pub mod spatial;
pub mod telemetry;
pub mod temporal;

/// Convenient re-exports of core `Sarita Stream` types.
pub mod prelude {
    pub use crate::ast::{ActionNode, BinaryOp, ExpressionNode, RuleEntry, UnaryOp};
    pub use crate::cep::{
        BoundedOutOfOrdernessGenerator, CEPPatternParser, CountSlidingWindow, EventStream,
        EventWindow, IngestResult, JoinedRuleEvent, NegativeCondition, Pattern, PatternContiguity,
        PatternMatch, PatternMatcher, PatternQuantifier, PatternRun, PatternStage, RuleEvent,
        SessionWindow, StreamTriggerPolicy, TemporalInterval, TemporalJoinCoordinator,
        TemporalJoinType, TimeSlidingWindow, TimeTumblingWindow, Watermark, WatermarkGenerator,
        WindowAggregator, WindowSnapshot,
    };
    pub use crate::collections::{MonotonicDeque, MonotonicOrder, PathTrie, RingBuffer};
    pub use crate::decision_table::{
        CSVParser, DecisionTableCompiler, DecisionTableConfiguration, DecisionTableHitPolicy,
    };
    pub use crate::engine::{
        ConflictResolver, KnowledgeBase, RuleEngine, SalienceResolver, WorkingMemory,
    };
    pub use crate::error::{Result, StreamError};
    #[cfg(feature = "grpc")]
    pub use crate::grpc::{
        ActionResponse, ExecuteRequest, ExecuteResponse, GrpcStatus, GrpcStatusCode, HealthRequest,
        HealthResponse, ListRulesetsRequest, ListRulesetsResponse, RegisterRulesetRequest,
        RuleEngineGrpcClient, RuleEngineGrpcService, RulesetSummary, build_grpc_router,
    };
    pub use crate::linter::{LintCategory, LintIssue, LintReport, LintSeverity, RuleLinter};
    pub use crate::model::{DataContext, FactValue};
    #[cfg(feature = "runtime")]
    pub use crate::pipeline::{
        BackpressureStrategy, BroadcastEventSink, BufferedStreamSink, ChannelSource,
        DeadLetterPolicy, EventProjectionExt, EventSchema, EventValidationResult, ExpectedFactType,
        GeneratorSource, InMemoryEventSink, JsonLineFileSink, JsonLineFileSource, PipelineMetrics,
        PollingSource, SinkBatchPolicy, StreamPipeline, StreamPipelineBuilder, StreamSink,
        StreamSource,
    };
    pub use crate::ruleflow::{
        PipelineStage, RuleflowError, RuleflowPipeline, SalienceBands, SalienceTier, StageCondition,
    };
    pub use crate::schema::{
        FactSchema, PropertyContract, PropertyMismatch, PropertyType, SchemaValidationReport,
        SchemaValidator,
    };
    pub use crate::spatial::{
        BingQuadKey, GeofenceTransition, Geohash, LineString, MultiPolygon, Point, Point3D,
        Polygon, Rect, SpatialCache, SpatialGeometry, detect_transition,
    };
    pub use crate::telemetry::{
        AuditLoggerListener, ExecutionReport, FactChangeEvent, FactWatcherListener,
        MetricsEventListener, RuleEventListener, RuleExecutionTrace, SubscriptionToken,
        TelemetryDispatcher,
    };
    pub use crate::temporal::{
        Active, FsmState, Idle, RuleClock, RuleTimerEntry, RuleTimerScheduler, RuntimeFsm,
        Suspended, SystemClock, Terminated, TypestateMachine, VirtualClock,
    };
}

pub use error::{Result, StreamError};
pub use prelude::{DataContext, FactValue, KnowledgeBase, RuleEngine};
