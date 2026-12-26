// Copyright (c) 2026 the Sarita project authors

//! HTML document template for the interactive web visualizer.

use super::css::VISUALIZER_CSS;
use super::js::VISUALIZER_JS;

/// Renders the complete HTML Single Page Application (SPA) for the visualizer.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn render_html() -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Sarita Stream | Production Rule Engine &amp; CEP Console</title>
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=Fira+Code:wght@400;500;600&family=Inter:wght@400;500;600;700&display=swap" rel="stylesheet">
  <style>{VISUALIZER_CSS}</style>
</head>
<body>
  <header>
    <div class="logo-group">
      <div class="logo-icon">M</div>
      <div class="logo-title">Sarita Stream</div>
      <div class="logo-badge">Rust 2024</div>
    </div>
    <nav>
      <button class="nav-btn active" onclick="switchTab('tab-overview')">Overview</button>
      <button class="nav-btn" onclick="switchTab('tab-playground')">GRL Playground</button>
      <button class="nav-btn" onclick="switchTab('tab-rulesets')">Rulesets</button>
      <button class="nav-btn" onclick="switchTab('tab-sessions')">Sessions</button>
      <button class="nav-btn" onclick="switchTab('tab-streams')">Stream Log</button>
    </nav>
    <div class="status-indicator">
      <div class="status-dot" id="sse-dot"></div>
      <span id="sse-status-text">Connecting SSE...</span>
    </div>
  </header>

  <main>
    <!-- Tab 1: Overview -->
    <div id="tab-overview" class="tab-content active">
      <div class="metrics-grid">
        <div class="metric-box">
          <div class="metric-label">Active Rulesets</div>
          <div class="metric-value" id="metric-rulesets">0</div>
          <div class="metric-sub">Compiled KnowledgeBases</div>
        </div>
        <div class="metric-box">
          <div class="metric-label">Active Sessions</div>
          <div class="metric-value" id="metric-sessions">0</div>
          <div class="metric-sub">Working Memory Contexts</div>
        </div>
        <div class="metric-box">
          <div class="metric-label">Engine Edition</div>
          <div class="metric-value" style="font-size:1.4rem;">Rust 2024</div>
          <div class="metric-sub">Zero-Unsafe &amp; SIMD Capable</div>
        </div>
        <div class="metric-box">
          <div class="metric-label">WAL Persistence</div>
          <div class="metric-value" style="font-size:1.4rem;">Length-Prefixed</div>
          <div class="metric-sub">CRC32 Framed &amp; Race-Free</div>
        </div>
      </div>

      <div class="card">
        <div class="card-header">
          <h2 class="card-title">Live Egress &amp; Stream Events</h2>
          <span class="badge badge-emerald">Server-Sent Events</span>
        </div>
        <div class="log-feed" id="event-log-feed">
          <div class="log-item">
            <span class="log-time">00:00:00</span>
            <span class="log-msg" style="color:var(--text-dim)">Console initialized. Awaiting engine events...</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Tab 2: Playground -->
    <div id="tab-playground" class="tab-content">
      <div class="card">
        <div class="card-header">
          <h2 class="card-title">Interactive GRL Rule Playground</h2>
          <button class="btn btn-primary" onclick="runPlayground()">Execute Rules</button>
        </div>
        <div class="playground-grid">
          <div>
            <div class="editor-label">GRL Script</div>
            <textarea class="code-editor" id="playground-script">rule SpeedAlert "Detect vehicle speeding" salience 10 {{
    when Speed > 80 && Weather == "Rainy"
    then Alert = true; Penalty = 150;
}}

rule StandardFine "Base penalty" salience 5 {{
    when Speed > 80 && Weather != "Rainy"
    then Alert = true; Penalty = 50;
}}</textarea>
            <div class="editor-label" style="margin-top:1rem;">Initial Facts (JSON)</div>
            <textarea class="code-editor" id="playground-facts" style="height:120px;">{{
  "Speed": 95,
  "Weather": "Rainy"
}}</textarea>
          </div>
          <div>
            <div class="editor-label">Execution Results</div>
            <div class="results-panel" id="playground-results">
              <span style="color:var(--text-dim)">Click "Execute Rules" to evaluate rules against working memory facts.</span>
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- Tab 3: Rulesets -->
    <div id="tab-rulesets" class="tab-content">
      <div class="card">
        <div class="card-header">
          <h2 class="card-title">Registered Rulesets</h2>
          <button class="btn btn-primary" onclick="loadRulesets()">Refresh</button>
        </div>
        <div class="table-wrapper">
          <table class="data-table">
            <thead>
              <tr>
                <th>Ruleset Name</th>
                <th>Version</th>
                <th>Rule Count</th>
                <th>Rules</th>
              </tr>
            </thead>
            <tbody id="rulesets-tbody">
              <tr><td colspan="4" style="color:var(--text-dim)">Click Refresh or register via REST /api/v1/rulesets</td></tr>
            </tbody>
          </table>
        </div>
      </div>
    </div>

    <!-- Tab 4: Sessions -->
    <div id="tab-sessions" class="tab-content">
      <div class="card">
        <div class="card-header">
          <h2 class="card-title">Active Rule Sessions</h2>
          <button class="btn btn-primary" onclick="loadSessions()">Refresh</button>
        </div>
        <div id="sessions-container" style="color:var(--text-muted);font-size:0.9rem;">
          Stateful sessions managed via WAL are displayed here.
        </div>
      </div>
    </div>

    <!-- Tab 5: Stream Log -->
    <div id="tab-streams" class="tab-content">
      <div class="card">
        <div class="card-header">
          <h2 class="card-title">Real-Time Event Stream Monitor</h2>
          <span class="badge badge-cyan">Subscribed to /api/v1/events/sse</span>
        </div>
        <p style="color:var(--text-muted);margin-bottom:1rem;font-size:0.85rem;">
          Continuous event egress stream broadcasting rule fires, CEP window snapshots, and pattern detections.
        </p>
      </div>
    </div>
  </main>

  <script>{VISUALIZER_JS}</script>
</body>
</html>"#
    )
}
