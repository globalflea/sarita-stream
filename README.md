# Sarita Stream

A rule engine and event-stream processing in Rust, as a library with an optional server. Rules are text: a name, a
priority, a condition (`when`) and actions (`then`) on named facts.

The rule language is the one defined by the [Grule Rule Engine](https://github.com/hyperjumptech/grule-rule-engine), and
parts of this engine and its built-in functions are ported from it.

- `parser`, `ast`, `engine`, `model`: reading rules, and firing them by priority until none applies or a limit is reached.
- `functions`: the built-in functions for text, numbers, dates, lists, JSON, statistics and places.
- `linter`, `schema`, `decision_table`, `ruleflow`: finding mistakes in rules, checking facts against a schema, rules from
  CSV tables, and rule sets in stages.
- `cep`: windows, patterns and joins over events by their own time, with watermarks and late events.
- `spatial`: geometry and geofences for rules, on [sarita-spatial](https://github.com/globalflea/sarita-spatial).
- `pipeline`, `server`, `grpc`: sources and sinks joined into pipelines, an HTTP and WebSocket server, a gRPC service.
- `ffi`: a C interface to the rule engine; the header is `include/sarita_stream.h`.

## Status

Version 0.x: the interface may change between versions.

## Use

The crate is not on crates.io. Depend on it by git tag (replace `<tag>` with one from the repository's tag list):

```toml
[dependencies]
sarita-stream = { git = "https://github.com/globalflea/sarita-stream", tag = "<tag>" }
```

```rust
use sarita_stream::parser::parse_rules;
use sarita_stream::prelude::*;

fn main() -> Result<()> {
    let mut kb = KnowledgeBase::new();
    for rule in parse_rules(r#"rule Fast salience 10 { when Speed > 80 then Alert = true; Complete(); }"#)? {
        kb.add_rule(rule);
    }
    let mut facts = DataContext::new();
    facts.insert("Speed", 85);
    RuleEngine::new().execute(&kb, &mut facts)?;
    println!("{:?}", facts.get("Alert"));
    Ok(())
}
```

Features:

- `server` (on by default): the server, its log, and the programs `server` (which needs `grpc` too) and
  `wal_export`. It includes `runtime`.
- `grpc` (on by default): the gRPC service and client. It includes `server`.
- `runtime`: the parts that need Tokio: pipelines, keyed streams, conditions evaluated in parallel.
  For now it builds only together with `server`.

With default features off, the rule language, the engine, the functions and the C interface remain.

**The server is open.** The program `server` listens on all network interfaces unless told otherwise, and has no
authentication or TLS. Its HTTP side also accepts requests from every web origin, so any web page open in a browser that can
reach the server can call it, even when it listens only on your own machine. Start it with `--host 127.0.0.1` (or the
environment variable `HOST`), and put it behind something that authenticates before anyone else can reach it.

**Its built-in page loads fonts from Google.** The page at `/` and `/dashboard` asks the browser to fetch the fonts Inter
and Fira Code from Google's font service (`fonts.googleapis.com` and `fonts.gstatic.com`), so Google sees the address of
whoever opens it. Without access to them the browser uses its own fonts. The links are in `src/server/visualizer/html.rs`.

## Build and test

Needs Rust 1.88 or newer.

```sh
cargo build
cargo test
cargo test --no-default-features --lib
```

One test, `test_high_throughput_pipeline_benchmark`, asks for a speed that a slow machine may not reach; leave it out with
`cargo test -- --skip test_high_throughput_pipeline_benchmark`.

## How this was built

Much of this code was written with AI coding assistants, Anthropic's Claude and Google's Gemini, under the author's direction and review. The author is responsible for it.

## Licence

Apache License, Version 2.0; parts are derived from projects under this and other open licences. See [LICENSE](LICENSE),
[NOTICE](NOTICE) and [LICENSES](LICENSES).
