// Copyright (c) 2026 the Sarita project authors

//! Embedded client-side Vanilla JavaScript controlling visualizer interaction and SSE feeds.

/// Interactive client-side JavaScript for tabs, SSE listener, and playground execution.
pub const VISUALIZER_JS: &str = r#"
function switchTab(tabId) {
  document.querySelectorAll('.tab-content').forEach(el => el.classList.remove('active'));
  document.querySelectorAll('.nav-btn').forEach(el => el.classList.remove('active'));
  const target = document.getElementById(tabId);
  if (target) target.classList.add('active');
  const btn = document.querySelector(`button[onclick="switchTab('${tabId}')"]`);
  if (btn) btn.classList.add('active');

  if (tabId === 'tab-rulesets') loadRulesets();
  if (tabId === 'tab-sessions') loadSessions();
}

function appendLog(text, color) {
  const feed = document.getElementById('event-log-feed');
  if (!feed) return;
  const time = new Date().toLocaleTimeString();
  const div = document.createElement('div');
  div.className = 'log-item';
  div.innerHTML = `<span class="log-time">${time}</span><span class="log-msg" style="color:${color || '#f1f5f9'}">${text}</span>`;
  feed.appendChild(div);
  feed.scrollTop = feed.scrollHeight;
}

function connectSSE() {
  const dot = document.getElementById('sse-dot');
  const status = document.getElementById('sse-status-text');
  try {
    const es = new EventSource('/api/v1/events/sse');
    es.onopen = () => {
      if (dot) dot.style.background = 'var(--emerald)';
      if (status) status.innerText = 'SSE Connected';
      appendLog('Live SSE stream connected to /api/v1/events/sse', 'var(--emerald)');
    };
    es.onmessage = (ev) => {
      if (ev.data === 'heartbeat') return;
      try {
        const data = JSON.parse(ev.data);
        if (data.type === 'playground_execution') {
          appendLog(`Playground evaluation: fired [${data.fired_rules.join(', ')}] in ${data.duration_ms.toFixed(2)}ms`, 'var(--cyan)');
        } else {
          appendLog(`Stream event: ${ev.data}`, 'var(--purple)');
        }
      } catch {
        appendLog(`Received: ${ev.data}`, 'var(--text-muted)');
      }
      refreshStats();
    };
    es.onerror = () => {
      if (dot) dot.style.background = 'var(--rose)';
      if (status) status.innerText = 'SSE Disconnected';
      es.close();
      setTimeout(connectSSE, 4000);
    };
  } catch (e) {
    console.error('SSE connection error', e);
  }
}

async function refreshStats() {
  try {
    const res = await fetch('/health');
    if (!res.ok) return;
    const data = await res.json();
    const rsEl = document.getElementById('metric-rulesets');
    const sessEl = document.getElementById('metric-sessions');
    if (rsEl) rsEl.innerText = data.active_rulesets;
    if (sessEl) sessEl.innerText = data.active_sessions;
  } catch (e) {
    console.error('Stats poll error', e);
  }
}

async function runPlayground() {
  const script = document.getElementById('playground-script').value;
  let facts = {};
  try {
    const rawFacts = document.getElementById('playground-facts').value.trim();
    if (rawFacts) facts = JSON.parse(rawFacts);
  } catch (err) {
    alert('Invalid JSON in Initial Facts input');
    return;
  }

  const resultsPanel = document.getElementById('playground-results');
  resultsPanel.innerHTML = '<span style="color:var(--text-dim)">Evaluating rule engine...</span>';

  try {
    const res = await fetch('/api/v1/playground/execute', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ script, facts })
    });
    const data = await res.json();

    if (!data.success) {
      resultsPanel.innerHTML = `<div style="color:var(--rose)"><strong>Execution Failed:</strong><br>${data.error}</div>`;
      return;
    }

    let html = `<div style="color:var(--emerald);margin-bottom:0.75rem;"><strong>Execution Succeeded</strong> (${data.duration_ms.toFixed(2)}ms)</div>`;
    html += `<div style="margin-bottom:0.5rem;"><strong style="color:var(--cyan)">Fired Rules (${data.fired_rules.length}):</strong> ${data.fired_rules.join(', ') || 'None'}</div>`;
    html += `<div><strong style="color:var(--purple)">Working Memory Facts:</strong><pre style="margin-top:0.35rem;color:#e2e8f0;">${JSON.stringify(data.facts, null, 2)}</pre></div>`;
    resultsPanel.innerHTML = html;
  } catch (e) {
    resultsPanel.innerHTML = `<div style="color:var(--rose)">Network error: ${e.message}</div>`;
  }
}

async function loadRulesets() {
  const tbody = document.getElementById('rulesets-tbody');
  if (!tbody) return;
  tbody.innerHTML = '<tr><td colspan="4" style="color:var(--text-dim)">Loading rulesets...</td></tr>';

  try {
    const res = await fetch('/api/v1/rulesets');
    const rulesets = await res.json();
    if (rulesets.length === 0) {
      tbody.innerHTML = '<tr><td colspan="4" style="color:var(--text-dim)">No compiled rulesets found.</td></tr>';
      return;
    }
    let html = '';
    rulesets.forEach(rs => {
      html += `<tr>
        <td><strong>${rs.name}</strong></td>
        <td><span class="badge badge-cyan">${rs.version}</span></td>
        <td>${rs.rule_count} rules</td>
        <td style="color:var(--text-muted);font-family:var(--font-mono);font-size:0.75rem;">${rs.rules.join(', ')}</td>
      </tr>`;
    });
    tbody.innerHTML = html;
  } catch (e) {
    tbody.innerHTML = `<tr><td colspan="4" style="color:var(--rose)">Failed to load: ${e.message}</td></tr>`;
  }
}

async function loadSessions() {
  const container = document.getElementById('sessions-container');
  if (!container) return;
  container.innerHTML = '<span style="color:var(--text-dim)">No persistent sessions listed. Use REST /api/v1/sessions to spawn stateful instances.</span>';
}

document.addEventListener('DOMContentLoaded', () => {
  connectSSE();
  refreshStats();
  setInterval(refreshStats, 5000);
});
"#;
