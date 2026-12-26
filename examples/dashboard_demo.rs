// Copyright (c) 2026 the Sarita project authors

//! Interactive Live Dashboard Demo simulating cloud infrastructure and autonomous resiliency.

#![deny(unsafe_code)]

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use sarita_stream::model::DataContext;
use sarita_stream::prelude::*;
use sarita_stream::server::app::{AppState, create_app};

const DEMO_GRL: &str = r#"
rule AutoscalerEmergencyCooldown salience 900 {
    when
        cluster.cpu_utilization > 90.0 && cluster.cooling_active == false
    then
        cluster.cooling_active = true;
        cluster.alert_state = "EMERGENCY_COOLING";
}

rule ScaleOutPods salience 500 {
    when
        cluster.cpu_utilization > 75.0 && cluster.replica_count < 10
    then
        cluster.replica_count = cluster.replica_count + 2;
        cluster.scaling_action = "SCALE_OUT";
}

rule ScaleInPods salience 100 {
    when
        cluster.cpu_utilization < 30.0 && cluster.replica_count > 2
    then
        cluster.replica_count = cluster.replica_count - 1;
        cluster.scaling_action = "SCALE_IN";
}
"#;

fn print_banner(addr: SocketAddr) {
    println!(
        "\x1b[36m╔══════════════════════════════════════════════════════════════════════════════╗\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[1m\x1b[32m🚀 Sarita Stream Interactive Live Dashboard Demo\x1b[0m                         \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m     Autonomous Cloud Infrastructure & Cyber-Physical Resiliency System       \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m╠══════════════════════════════════════════════════════════════════════════════╣\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[1m🌐 Web Dashboard:\x1b[0m        \x1b[34mhttp://{addr}/dashboard\x1b[0m                    \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[1m📡 Real-Time SSE Stream:\x1b[0m \x1b[34mhttp://{addr}/api/v1/events/sse\x1b[0m             \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[1m🔌 WebSocket Egress:\x1b[0m     \x1b[34mws://{addr}/ws/cep\x1b[0m                          \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[1m📊 Prometheus Metrics:\x1b[0m   \x1b[34mhttp://{addr}/metrics\x1b[0m                        \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m╠══════════════════════════════════════════════════════════════════════════════╣\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[33m• Pre-loaded Ruleset:\x1b[0m    ClusterAutoscaler (Autoscaling, Emergency Cooldown)   \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[33m• Event Simulator:\x1b[0m       Active (emitting fluctuating metrics every 1.5s)     \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m╠══════════════════════════════════════════════════════════════════════════════╣\x1b[0m"
    );
    println!(
        "\x1b[36m║\x1b[0m  \x1b[35mPress [Ctrl+C] at any time in this terminal to shut down cleanly.\x1b[0m            \x1b[36m║\x1b[0m"
    );
    println!(
        "\x1b[36m╚══════════════════════════════════════════════════════════════════════════════╝\x1b[0m\n"
    );
    println!("Open http://{addr}/dashboard in your browser to inspect and interact!");
}

fn spawn_telemetry_simulator(app_state: &AppState) -> tokio::task::JoinHandle<()> {
    let hub_clone = Arc::clone(&app_state.hub);
    let repo_clone = Arc::clone(&app_state.repository);

    tokio::spawn(async move {
        let engine = RuleEngine::new();
        let mut step: u64 = 0;
        let mut cpu = 65.0f64;
        let mut replicas = 4i64;
        let mut cooling = false;

        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            step += 1;

            let delta = match step % 8 {
                0..=3 => 8.5,
                4..=6 => -9.0,
                _ => 15.0,
            };
            cpu = (cpu + delta).clamp(15.0, 98.0);

            let mut cluster_map = HashMap::new();
            cluster_map.insert("cpu_utilization".to_string(), FactValue::Real(cpu));
            cluster_map.insert("replica_count".to_string(), FactValue::Integer(replicas));
            cluster_map.insert("cooling_active".to_string(), FactValue::Boolean(cooling));

            let mut context = DataContext::new();
            context.insert("cluster", FactValue::Object(cluster_map));

            if let Some(kb) = repo_clone.get("ClusterAutoscaler") {
                let _ = engine.execute(&kb, &mut context);
                if let Some(FactValue::Object(res)) = context.get("cluster") {
                    if let Some(FactValue::Integer(r)) = res.get("replica_count") {
                        replicas = *r;
                    }
                    if let Some(FactValue::Boolean(c)) = res.get("cooling_active") {
                        cooling = *c;
                    }
                }
            }

            let broadcast_msg = serde_json::json!({
                "type": "telemetry_pulse",
                "step": step,
                "cpu_utilization": cpu,
                "replica_count": replicas,
                "cooling_active": cooling
            })
            .to_string();

            hub_clone.publish(&broadcast_msg);
        }
    })
}

#[tokio::main]
async fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);

    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let addr: SocketAddr = format!("{host}:{port}").parse()?;

    println!("Initializing Sarita Stream Interactive Dashboard Demo...");
    let app_state = AppState::new();

    app_state
        .repository
        .register_grl("ClusterAutoscaler", DEMO_GRL, "1.0.0")?;

    let sim_handle = spawn_telemetry_simulator(&app_state);

    let app = create_app(app_state);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    print_banner(addr);

    tokio::select! {
        res = axum::serve(listener, app) => {
            if let Err(e) = res { eprintln!("Dashboard server encountered error: {e}"); }
        }
        _ = tokio::signal::ctrl_c() => {
            println!("\nShutdown signal received. Terminating dashboard demo cleanly.");
        }
    }

    sim_handle.abort();
    Ok(())
}
