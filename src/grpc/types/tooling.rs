// Copyright (c) 2026 the Sarita project authors

//! gRPC wire message types for rule static linting, decision table compilation, and spatial predicates.

use serde::{Deserialize, Serialize};

/// Request message to lint a GRL script.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintRulesetRequest {
    /// Raw GRL source code to analyze.
    pub source: String,
}

/// Structured diagnostic warning or error from linter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintDiagnosticProto {
    /// Severity level ("ERROR", "WARNING", "INFO").
    pub severity: String,
    /// Diagnostic description message.
    pub message: String,
    /// 1-indexed source line.
    pub line: i32,
    /// 1-indexed source column.
    pub column: i32,
    /// Rule name associated with the diagnostic.
    pub rule_name: String,
}

/// Response containing lint diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LintRulesetResponse {
    /// True if the script is free of errors.
    pub is_valid: bool,
    /// Diagnostics list.
    pub diagnostics: Vec<LintDiagnosticProto>,
    /// Formatted human-readable report.
    pub formatted_description: String,
}

/// Request to compile a CSV decision table into a GRL ruleset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompileDecisionTableRequest {
    /// Target ruleset name.
    pub name: String,
    /// Raw CSV content.
    pub csv_content: String,
    /// Version string.
    #[serde(default)]
    pub version: String,
}

/// Coordinate pair `[longitude, latitude]` in gRPC wire format.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SpatialCoordinateProto {
    /// Longitude (or X) in degrees.
    pub longitude: f64,
    /// Latitude (or Y) in degrees.
    pub latitude: f64,
}

/// Request to evaluate a spatial/geodesic predicate or distance calculation via gRPC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvaluateSpatialPredicateRequest {
    /// Predicate name (`"within_radius"`, `"contains"`, `"bbox_contains"`, `"distance_meters"`, `"bearing"`).
    pub predicate: String,
    /// Primary subject coordinate.
    pub point: SpatialCoordinateProto,
    /// Secondary target coordinate (for distance, radius, or bearing predicates).
    #[serde(default)]
    pub target_point: Option<SpatialCoordinateProto>,
    /// Radius threshold in meters (for `"within_radius"`).
    #[serde(default)]
    pub radius_meters: f64,
    /// Polygon exterior ring coordinates (for `"contains"`).
    #[serde(default)]
    pub polygon: Vec<SpatialCoordinateProto>,
    /// Axis-aligned bounding box `[min_lon, min_lat, max_lon, max_lat]` (for `"bbox_contains"`).
    #[serde(default)]
    pub bbox: Vec<f64>,
}

/// Response from evaluating a spatial predicate.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvaluateSpatialPredicateResponse {
    /// Predicate name evaluated.
    pub predicate: String,
    /// Boolean result of containment or threshold check.
    pub matched: bool,
    /// Computed geodesic distance in meters (if applicable).
    pub distance_meters: f64,
    /// Computed initial bearing in degrees `[0, 360)` (if applicable).
    pub bearing_degrees: f64,
}
