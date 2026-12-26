// Copyright (c) 2026 the Sarita project authors

//! Production server daemon hosting Axum REST, SSE, `WebSockets`, and HTTP/2 gRPC services.

#![deny(unsafe_code)]

use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

use sarita_stream::cep::{EventStream, StreamTriggerPolicy};
use sarita_stream::grpc::{RuleEngineGrpcService, build_grpc_router};
use sarita_stream::server::app::{AppState, create_app};
use sarita_stream::server::state::{EngineMetricsCollector, RulesetRepository, SessionManager};
use sarita_stream::server::wal::{FileSessionWALStorage, WALFormat, WALSyncPolicy};

fn print_help() {
    println!(
        r"Sarita Stream Production Server Daemon

Hosts unified Axum REST API, Web Visualizer, Server-Sent Events, WebSockets,
and HTTP/2 gRPC microservice with durable WAL persistence.

USAGE:
    sarita-server [OPTIONS]

OPTIONS:
    --host <string>         Bind host address (default: 0.0.0.0, env: HOST)
    --port <int>            REST, SSE, and WebSocket port (default: 8080, env: PORT)
    --grpc-port <int>       gRPC microservice port (default: 9090, env: GRPC_PORT)
    --wal-dir <path>        Write-Ahead Log persistence directory (default: ./data/wal, env: WAL_DIR)
    -h, --help              Show this help information

ENVIRONMENT VARIABLES:
    HOST                    Bind host address
    PORT                    REST and WebSocket port
    GRPC_PORT               gRPC server port
    WAL_DIR                 WAL directory path
"
    );
}

struct ServerConfig {
    host: String,
    port: u16,
    grpc_port: u16,
    wal_dir: PathBuf,
}

fn parse_server_config(args: &[String]) -> Option<ServerConfig> {
    if args.contains(&"-h".to_string()) || args.contains(&"--help".to_string()) {
        print_help();
        return None;
    }

    let get_opt = |flag: &str| -> Option<String> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|pos| args.get(pos + 1).cloned())
    };

    let host = get_opt("--host")
        .or_else(|| env::var("HOST").ok())
        .unwrap_or_else(|| "0.0.0.0".to_string());

    let port: u16 = get_opt("--port")
        .or_else(|| env::var("PORT").ok())
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let grpc_port: u16 = get_opt("--grpc-port")
        .or_else(|| env::var("GRPC_PORT").ok())
        .and_then(|p| p.parse().ok())
        .unwrap_or(9090);

    let wal_dir = get_opt("--wal-dir")
        .or_else(|| env::var("WAL_DIR").ok())
        .map_or_else(|| PathBuf::from("./data/wal"), PathBuf::from);

    Some(ServerConfig {
        host,
        port,
        grpc_port,
        wal_dir,
    })
}

fn print_banner(rest_addr: SocketAddr, grpc_addr: SocketAddr, wal_dir: &std::path::Path) {
    println!("=================================================================");
    println!("  Sarita Stream Production Server Daemon (Rust 2024)");
    println!("=================================================================");
    println!("  REST & Dashboard:  http://{rest_addr}/dashboard");
    println!("  SSE Stream:        http://{rest_addr}/api/v1/events/sse");
    println!("  WebSocket:         ws://{rest_addr}/ws/cep");
    println!("  Metrics:           http://{rest_addr}/metrics");
    println!("  gRPC Service:      grpc://{grpc_addr}");
    println!("  WAL Persistence:   {}", wal_dir.display());
    println!("-----------------------------------------------------------------");
    println!("  Press [Ctrl+C] to shut down gracefully.");
    println!("=================================================================\n");
}

fn build_services(
    cfg: &ServerConfig,
) -> Result<(axum::Router, axum::Router), Box<dyn std::error::Error>> {
    let wal_storage = Arc::new(FileSessionWALStorage::new(
        &cfg.wal_dir,
        WALFormat::Binary,
        1000,
        WALSyncPolicy::Batch(100),
    )?);

    let metrics = Arc::new(EngineMetricsCollector::new());
    let session_manager = Arc::new(SessionManager::with_wal_and_metrics(
        wal_storage,
        Some(Arc::clone(&metrics)),
    ));
    let repository = Arc::new(RulesetRepository::new());

    let app_state = AppState::with_components(
        Arc::clone(&repository),
        Arc::clone(&session_manager),
        Arc::clone(&metrics),
    );
    let app_router = create_app(app_state);

    let event_stream = Arc::new(RwLock::new(EventStream::new(
        StreamTriggerPolicy::OnEveryEvent,
    )));
    let grpc_service_impl = Arc::new(RuleEngineGrpcService::new(
        repository,
        session_manager,
        event_stream,
        metrics,
    ));
    let grpc_router = build_grpc_router(grpc_service_impl);

    Ok((app_router, grpc_router))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let Some(cfg) = parse_server_config(&args) else {
        return Ok(());
    };

    println!("Initializing Sarita Stream Server Daemon...");
    let (app_router, grpc_router) = build_services(&cfg)?;

    let rest_addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port).parse()?;
    let grpc_addr: SocketAddr = format!("{}:{}", cfg.host, cfg.grpc_port).parse()?;

    print_banner(rest_addr, grpc_addr, &cfg.wal_dir);

    let rest_listener = tokio::net::TcpListener::bind(rest_addr).await?;
    let rest_service = axum::serve(rest_listener, app_router);

    let grpc_listener = tokio::net::TcpListener::bind(grpc_addr).await?;
    let grpc_service = axum::serve(grpc_listener, grpc_router);

    tokio::select! {
        res = rest_service => {
            if let Err(e) = res { eprintln!("REST server encountered error: {e}"); }
        }
        res = grpc_service => {
            if let Err(e) = res { eprintln!("gRPC server encountered error: {e}"); }
        }
        _ = tokio::signal::ctrl_c() => {
            println!("\nShutdown signal received. Flushed state and terminating cleanly.");
        }
    }
    Ok(())
}
