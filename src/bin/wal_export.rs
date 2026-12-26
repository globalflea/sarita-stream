// Copyright (c) 2026 the Sarita project authors

//! Command-line interface for exporting `Sarita Stream` WAL logs to RFC 4180 CSV format.

#![deny(unsafe_code)]

use std::env;
use std::path::PathBuf;
use std::process;

use sarita_stream::server::wal::WalExporter;

fn print_help() {
    println!(
        r"Sarita Stream WAL Export Tool

Exports Sarita Stream Write-Ahead Log (.wal, .binwal) files into RFC 4180 compliant CSV,
sorted by default in reverse chronological order (newest at top).

USAGE:
    sarita-wal-export <directory-or-file> [OPTIONS]

ARGUMENTS:
    <directory-or-file>     Path to the directory containing .wal/.binwal files, or a single WAL file.

OPTIONS:
    -o, --output <path>     Export all WAL records across all files into a single unified CSV file.
                            If omitted, each WAL file is exported to an adjacent .csv file.
    --forward               Sort records in forward chronological order (oldest at top).
                            Default is reverse chronological order (newest at top).
    -h, --help              Show this help information.

EXAMPLES:
    # 1. Export each WAL file in the directory to its own .csv file (session1.csv, etc.):
    sarita-wal-export ./data/wal

    # 2. Merge all WAL files in the directory into a single sorted CSV file:
    sarita-wal-export ./data/wal -o ./reports/wal_audit.csv
"
    );
}

struct CliConfig {
    target: PathBuf,
    output_path: Option<String>,
    reverse_order: bool,
}

fn parse_cli_args(args: &[String]) -> Result<CliConfig, i32> {
    if args.contains(&"-h".to_string()) || args.contains(&"--help".to_string()) || args.len() < 2 {
        print_help();
        return Err(i32::from(args.len() < 2));
    }

    let mut input_path: Option<String> = None;
    let mut output_path: Option<String> = None;
    let mut reverse_order = true;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--output" => {
                if i + 1 < args.len() {
                    output_path = Some(args[i + 1].clone());
                    i += 2;
                    continue;
                }
            }
            "--forward" => reverse_order = false,
            arg if !arg.starts_with('-') && input_path.is_none() => {
                input_path = Some(arg.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let target = if let Some(t) = input_path {
        PathBuf::from(t)
    } else {
        eprintln!("Error: Missing input directory or WAL file path.\n");
        print_help();
        return Err(1);
    };

    Ok(CliConfig {
        target,
        output_path,
        reverse_order,
    })
}

fn execute_export(cfg: &CliConfig, exporter: WalExporter) -> Result<(), String> {
    let order_desc = if cfg.reverse_order {
        "newest first"
    } else {
        "oldest first"
    };

    if let Some(ref single_output) = cfg.output_path {
        println!("Exporting all files into unified CSV: {single_output} (sorted: {order_desc})...");
        let count = exporter
            .export_unified(&cfg.target, single_output, cfg.reverse_order)
            .map_err(|e| format!("Unified export failed: {e}"))?;
        println!("Successfully exported {count} total records into: {single_output}");
    } else {
        println!("Exporting each WAL file to individual .csv files (sorted: {order_desc})...");
        let results = exporter
            .export_directory(&cfg.target, cfg.reverse_order)
            .map_err(|e| format!("Directory export failed: {e}"))?;
        let mut total = 0;
        for res in &results {
            total += res.record_count;
            let f_name = res
                .wal_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("?");
            let c_name = res
                .csv_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("?");
            println!(
                "  [OK] {f_name} -> {c_name} ({} records, {:.3}s)",
                res.record_count, res.duration_secs
            );
        }
        println!(
            "Successfully exported {} file(s) ({total} total records).",
            results.len()
        );
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cfg = match parse_cli_args(&args) {
        Ok(c) => c,
        Err(code) => process::exit(code),
    };

    let files = match WalExporter::discover_wal_files(&cfg.target) {
        Ok(f) => f,
        Err(e) => {
            eprintln!(
                "Error discovering WAL files in '{}': {e}",
                cfg.target.display()
            );
            process::exit(1);
        }
    };

    if files.is_empty() {
        println!(
            "No WAL files (.wal, .binwal) found in: {}",
            cfg.target.display()
        );
        return;
    }

    println!(
        "Found {} WAL file(s) in {}",
        files.len(),
        cfg.target.display()
    );
    if let Err(msg) = execute_export(&cfg, WalExporter::new()) {
        eprintln!("{msg}");
        process::exit(1);
    }
}
