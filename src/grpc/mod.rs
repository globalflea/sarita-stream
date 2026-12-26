// Copyright (c) 2026 the Sarita project authors

//! High-performance gRPC microservice subsystem matching `rule_engine.proto`.

pub mod client;
pub mod codec;
pub mod server;
pub mod service;
pub mod service_cep;
pub mod service_tooling;
pub mod stream_ops;
pub mod types;

pub use client::RuleEngineGrpcClient;
pub use codec::{GrpcStatus, GrpcStatusCode, MAX_GRPC_FRAME_BYTES};
pub use server::build_grpc_router;
pub use service::RuleEngineGrpcService;
pub use types::*;
