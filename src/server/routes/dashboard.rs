// Copyright (c) 2026 the Sarita project authors

//! Dashboard web console route handler.

use axum::response::Html;

use crate::server::visualizer::render_html;

/// `GET /` and `GET /dashboard`
///
/// Renders the interactive single page application web visualizer.
pub async fn dashboard_handler() -> Html<String> {
    Html(render_html())
}
