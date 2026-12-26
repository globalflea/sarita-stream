// Copyright (c) 2026 the Sarita project authors

//! Embedded modern CSS design tokens and component stylesheets for the visualizer.

/// Complete CSS styling rules for the dark-mode glassmorphic visualizer.
pub const VISUALIZER_CSS: &str = r"
:root {
  --bg-base: #06080e;
  --bg-surface: #0c111d;
  --bg-card: rgba(16, 23, 39, 0.72);
  --bg-card-hover: rgba(23, 33, 56, 0.85);
  --border: rgba(255, 255, 255, 0.09);
  --border-focus: #06b6d4;
  --text-main: #f8fafc;
  --text-muted: #94a3b8;
  --text-dim: #64748b;
  --cyan: #06b6d4;
  --cyan-glow: rgba(6, 182, 212, 0.3);
  --purple: #8b5cf6;
  --emerald: #10b981;
  --amber: #f59e0b;
  --rose: #f43f5e;
  --font-sans: 'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif;
  --font-mono: 'Fira Code', 'SF Mono', Consolas, monospace;
}

* { box-sizing: border-box; margin: 0; padding: 0; }

body {
  font-family: var(--font-sans);
  background-color: var(--bg-base);
  color: var(--text-main);
  min-height: 100vh;
  display: flex;
  flex-direction: column;
  line-height: 1.5;
  background-image:
    radial-gradient(circle at 10% 15%, rgba(6, 182, 212, 0.08) 0%, transparent 40%),
    radial-gradient(circle at 90% 85%, rgba(139, 92, 246, 0.08) 0%, transparent 40%);
}

header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0.85rem 2rem;
  background: rgba(12, 17, 29, 0.85);
  backdrop-filter: blur(16px);
  border-bottom: 1px solid var(--border);
  position: sticky;
  top: 0;
  z-index: 100;
}

.logo-group { display: flex; align-items: center; gap: 0.75rem; }
.logo-icon {
  width: 34px; height: 34px;
  background: linear-gradient(135deg, var(--cyan), var(--purple));
  border-radius: 8px;
  display: flex; align-items: center; justify-content: center;
  font-weight: 800; color: #fff;
  box-shadow: 0 0 15px var(--cyan-glow);
}
.logo-title {
  font-size: 1.2rem; font-weight: 700; letter-spacing: -0.02em;
  background: linear-gradient(to right, #fff, #94a3b8);
  -webkit-background-clip: text; -webkit-text-fill-color: transparent;
}
.logo-badge {
  font-size: 0.7rem; font-weight: 600; text-transform: uppercase;
  padding: 0.15rem 0.5rem; border-radius: 4px;
  background: rgba(6, 182, 212, 0.15); color: var(--cyan);
  border: 1px solid rgba(6, 182, 212, 0.3);
}

nav { display: flex; gap: 0.5rem; }
.nav-btn {
  background: transparent; border: 1px solid transparent; color: var(--text-muted);
  padding: 0.45rem 0.9rem; border-radius: 6px; cursor: pointer;
  font-size: 0.85rem; font-weight: 500; transition: all 0.2s ease;
}
.nav-btn:hover { color: var(--text-main); background: rgba(255, 255, 255, 0.04); }
.nav-btn.active {
  color: #fff; background: rgba(6, 182, 212, 0.12);
  border-color: rgba(6, 182, 212, 0.35); box-shadow: 0 0 12px var(--cyan-glow);
}

.status-indicator { display: flex; align-items: center; gap: 0.5rem; font-size: 0.8rem; color: var(--text-muted); }
.status-dot {
  width: 8px; height: 8px; border-radius: 50%; background: var(--emerald);
  box-shadow: 0 0 8px rgba(16, 185, 129, 0.6);
  animation: pulse-dot 2s infinite ease-in-out;
}
@keyframes pulse-dot { 0%, 100% { opacity: 1; transform: scale(1); } 50% { opacity: 0.4; transform: scale(0.85); } }

main { flex: 1; padding: 2rem; max-width: 1440px; margin: 0 auto; width: 100%; }

.metrics-grid {
  display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 1.25rem; margin-bottom: 2rem;
}
.metric-box {
  background: var(--bg-card); backdrop-filter: blur(12px);
  border: 1px solid var(--border); border-radius: 10px;
  padding: 1.25rem 1.5rem; transition: transform 0.2s, border-color 0.2s;
}
.metric-box:hover { transform: translateY(-2px); border-color: rgba(6, 182, 212, 0.4); }
.metric-label { font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.05em; color: var(--text-dim); margin-bottom: 0.35rem; }
.metric-value { font-size: 1.75rem; font-weight: 700; color: #fff; }
.metric-sub { font-size: 0.75rem; color: var(--emerald); margin-top: 0.25rem; }

.tab-content { display: none; }
.tab-content.active { display: block; animation: fadeIn 0.2s ease-in-out; }
@keyframes fadeIn { from { opacity: 0; transform: translateY(4px); } to { opacity: 1; transform: translateY(0); } }

.card {
  background: var(--bg-card); backdrop-filter: blur(12px);
  border: 1px solid var(--border); border-radius: 12px;
  padding: 1.5rem; margin-bottom: 1.5rem;
}
.card-header {
  display: flex; align-items: center; justify-content: space-between;
  margin-bottom: 1.25rem; border-bottom: 1px solid var(--border); padding-bottom: 0.85rem;
}
.card-title { font-size: 1.05rem; font-weight: 600; color: #fff; }

.playground-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 1.5rem; }
@media (max-width: 900px) { .playground-grid { grid-template-columns: 1fr; } }

.editor-label { font-size: 0.8rem; font-weight: 600; text-transform: uppercase; color: var(--text-muted); margin-bottom: 0.5rem; }
textarea.code-editor {
  width: 100%; height: 260px; font-family: var(--font-mono); font-size: 0.85rem;
  background: rgba(6, 8, 14, 0.85); color: #e2e8f0; border: 1px solid var(--border);
  border-radius: 8px; padding: 1rem; resize: vertical; outline: none; line-height: 1.45;
}
textarea.code-editor:focus { border-color: var(--cyan); box-shadow: 0 0 10px var(--cyan-glow); }

.btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 0.5rem;
  padding: 0.6rem 1.25rem; border-radius: 6px; font-size: 0.85rem; font-weight: 600;
  cursor: pointer; transition: all 0.2s ease; border: none; outline: none;
}
.btn-primary {
  background: linear-gradient(135deg, var(--cyan), #0891b2); color: #fff;
  box-shadow: 0 0 15px var(--cyan-glow);
}
.btn-primary:hover { opacity: 0.92; transform: translateY(-1px); }

.results-panel {
  background: rgba(6, 8, 14, 0.85); border: 1px solid var(--border);
  border-radius: 8px; padding: 1rem; font-family: var(--font-mono);
  font-size: 0.85rem; min-height: 260px; overflow-y: auto;
}

.table-wrapper { width: 100%; overflow-x: auto; }
table.data-table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
table.data-table th {
  text-align: left; padding: 0.75rem 1rem; color: var(--text-dim);
  border-bottom: 1px solid var(--border); font-weight: 600; text-transform: uppercase; font-size: 0.75rem;
}
table.data-table td { padding: 0.75rem 1rem; border-bottom: 1px solid rgba(255, 255, 255, 0.04); }
table.data-table tr:hover td { background: rgba(255, 255, 255, 0.02); }

.badge {
  display: inline-block; padding: 0.2rem 0.5rem; border-radius: 4px;
  font-size: 0.7rem; font-weight: 600; text-transform: uppercase;
}
.badge-emerald { background: rgba(16, 185, 129, 0.15); color: var(--emerald); border: 1px solid rgba(16, 185, 129, 0.3); }
.badge-cyan { background: rgba(6, 182, 212, 0.15); color: var(--cyan); border: 1px solid rgba(6, 182, 212, 0.3); }
.badge-purple { background: rgba(139, 92, 246, 0.15); color: var(--purple); border: 1px solid rgba(139, 92, 246, 0.3); }

.log-feed {
  background: rgba(6, 8, 14, 0.85); border: 1px solid var(--border);
  border-radius: 8px; padding: 1rem; height: 320px; overflow-y: auto;
  font-family: var(--font-mono); font-size: 0.8rem;
}
.log-item { padding: 0.4rem 0; border-bottom: 1px solid rgba(255, 255, 255, 0.04); display: flex; gap: 0.75rem; }
.log-time { color: var(--text-dim); min-width: 80px; }
.log-msg { color: var(--text-main); flex: 1; word-break: break-word; }
";
