// Copyright (c) 2026 the Sarita project authors

//! Unary CEP stream management and spatial predicate RPCs for [`RuleEngineGrpcService`].

#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::missing_errors_doc,
    clippy::wildcard_imports
)]

use crate::grpc::codec::{GrpcStatus, GrpcStatusCode};
use crate::grpc::service::RuleEngineGrpcService;
use crate::grpc::types::*;
use crate::server::state::{CEPStreamManager, CEPStreamStats, CEPWindowConfig};
use crate::spatial::{Point, Polygon, Rect, SpatialGeometry, haversine_distance, initial_bearing};

impl RuleEngineGrpcService {
    /// Creates or reconfigures a named CEP stream (`CreateCEPStream`).
    pub async fn create_cep_stream(
        &self,
        req: CreateCEPStreamRequest,
    ) -> Result<StreamStatItemProto, GrpcStatus> {
        if req.stream_id.trim().is_empty() {
            return Err(GrpcStatus::error(
                GrpcStatusCode::InvalidArgument,
                "stream_id cannot be empty",
            ));
        }
        let windows: Vec<CEPWindowConfig> = req
            .windows
            .into_iter()
            .map(|w| CEPWindowConfig {
                name: w.name,
                window_type: if w.window_type.is_empty() {
                    "time_sliding".into()
                } else {
                    w.window_type
                },
                duration_secs: Some(if w.duration_seconds > 0.0 {
                    w.duration_seconds
                } else {
                    60.0
                }),
                max_count: Some(if w.max_count > 0 {
                    w.max_count as usize
                } else {
                    100
                }),
                allowed_lateness_secs: Some(w.allowed_lateness_seconds.max(0.0)),
            })
            .collect();
        let ruleset = (!req.ruleset.is_empty()).then_some(req.ruleset);
        let stats = self
            .cep_manager
            .create_stream(&req.stream_id, &windows, ruleset);
        Ok(stats_to_proto(stats))
    }

    /// Destroys a named CEP stream (`DestroyCEPStream`).
    pub async fn destroy_cep_stream(
        &self,
        req: DestroyCEPStreamRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        let removed = self.cep_manager.destroy_stream(&req.stream_id);
        Ok(ActionResponse {
            success: removed,
            message: if removed {
                format!("CEP stream '{}' destroyed", req.stream_id)
            } else {
                format!("CEP stream '{}' not found", req.stream_id)
            },
        })
    }

    /// Clears a named CEP stream (`ClearStream`).
    pub async fn clear_stream(
        &self,
        req: ClearStreamRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        let target = if req.stream_id.is_empty() {
            "default"
        } else {
            &req.stream_id
        };
        let cleared = self.cep_manager.clear_stream(target);
        Ok(ActionResponse {
            success: true,
            message: format!("Cleared {cleared} events from stream '{target}'"),
        })
    }

    /// Unary event ingestion (`EmitEvent` / `IngestCEPEvent`).
    pub async fn emit_event(&self, req: EmitEventRequest) -> Result<EmitEventResponse, GrpcStatus> {
        let stream_id = if req.stream_id.is_empty() {
            "default".to_string()
        } else {
            req.stream_id
        };
        let event_type = if req.event_type.is_empty() {
            "EVENT".to_string()
        } else {
            req.event_type
        };
        let facts = proto_to_fact_map(&req.payload);
        let event_id = format!("evt-{}-{}", stream_id, req.timestamp_millis);
        let event = CEPStreamManager::build_event(
            &event_id,
            &stream_id,
            &event_type,
            req.timestamp_millis,
            facts,
        );
        let kb = self
            .cep_manager
            .stream_ruleset_name(&stream_id)
            .and_then(|name| self.repository.get(&name));
        let _ = self
            .cep_manager
            .ingest_event(&stream_id, &event, kb.as_deref());
        let stats = self.cep_manager.get_or_default_stream_stats(&stream_id);
        Ok(EmitEventResponse {
            success: true,
            event_id,
            event_count: stats.events_ingested as i32,
            triggered_matches: Vec::new(),
        })
    }

    /// Alias for [`Self::emit_event`].
    pub async fn ingest_cep_event(
        &self,
        req: IngestCEPEventRequest,
    ) -> Result<IngestCEPEventResponse, GrpcStatus> {
        self.emit_event(req).await
    }

    /// Queries the current snapshot of a specific CEP window (`GetCEPWindowState`).
    pub async fn get_cep_window_state(
        &self,
        req: GetCEPWindowStateRequest,
    ) -> Result<WindowSnapshotProto, GrpcStatus> {
        let stream_id = if req.stream_id.is_empty() {
            "default"
        } else {
            &req.stream_id
        };
        let win_name = if req.window_name.is_empty() {
            "default"
        } else {
            &req.window_name
        };
        let snap = self
            .cep_manager
            .get_window_snapshot(stream_id, win_name)
            .ok_or_else(|| {
                GrpcStatus::error(
                    GrpcStatusCode::NotFound,
                    format!("Window '{win_name}' on stream '{stream_id}' not found"),
                )
            })?;
        let mut aggregates = snap.sums;
        for (k, v) in snap.averages {
            aggregates.insert(format!("{k}_avg"), v);
        }
        Ok(WindowSnapshotProto {
            stream_id: snap.stream_id,
            window_name: snap.window_name,
            event_count: snap.event_count as i32,
            aggregates,
            timestamp_millis: 0,
        })
    }

    /// Queries live stream statistics (`GetStreamStats` / `GetCEPStreamStats`).
    pub async fn get_stream_stats(
        &self,
        req: StreamStatsRequest,
    ) -> Result<StreamStatsResponse, GrpcStatus> {
        let streams = if req.stream_id.is_empty() {
            self.cep_manager
                .list_streams()
                .into_iter()
                .map(stats_to_proto)
                .collect()
        } else {
            vec![stats_to_proto(
                self.cep_manager.get_or_default_stream_stats(&req.stream_id),
            )]
        };
        Ok(StreamStatsResponse { streams })
    }

    /// Alias for [`Self::get_stream_stats`].
    pub async fn get_cep_stream_stats(
        &self,
        req: GetCEPStreamStatsRequest,
    ) -> Result<StreamStatsResponse, GrpcStatus> {
        self.get_stream_stats(req).await
    }

    /// Evaluates a spatial predicate or geodesic distance/bearing (`EvaluateSpatialPredicate`).
    pub async fn evaluate_spatial_predicate(
        &self,
        req: EvaluateSpatialPredicateRequest,
    ) -> Result<EvaluateSpatialPredicateResponse, GrpcStatus> {
        let pt = Point::new(req.point.longitude, req.point.latitude);
        let pred = req.predicate.to_ascii_lowercase();
        let matched: bool;
        let mut distance_meters = 0.0;
        let mut bearing_degrees = 0.0;

        match pred.as_str() {
            "within_radius" | "distance" | "distance_meters" | "bearing" => {
                let target = req.target_point.ok_or_else(|| {
                    GrpcStatus::error(
                        GrpcStatusCode::InvalidArgument,
                        "target_point is required for distance/radius/bearing predicates",
                    )
                })?;
                let tgt = Point::new(target.longitude, target.latitude);
                distance_meters = haversine_distance(&pt, &tgt);
                bearing_degrees = initial_bearing(&pt, &tgt);
                matched = if pred == "within_radius" {
                    distance_meters <= req.radius_meters
                } else {
                    true
                };
            }
            "contains" | "polygon_contains" => {
                let ring: Vec<Point> = req
                    .polygon
                    .iter()
                    .map(|c| Point::new(c.longitude, c.latitude))
                    .collect();
                let poly = Polygon::new(ring, Vec::new()).ok_or_else(|| {
                    GrpcStatus::error(
                        GrpcStatusCode::InvalidArgument,
                        "polygon requires at least 3 vertices",
                    )
                })?;
                matched = poly.contains_point(&pt);
            }
            "bbox_contains" | "rect_contains" => {
                if req.bbox.len() < 4 {
                    return Err(GrpcStatus::error(
                        GrpcStatusCode::InvalidArgument,
                        "bbox requires [min_lon, min_lat, max_lon, max_lat]",
                    ));
                }
                let rect = Rect::new(req.bbox[0], req.bbox[1], req.bbox[2], req.bbox[3]);
                matched = rect.contains_point(&pt);
            }
            other => {
                return Err(GrpcStatus::error(
                    GrpcStatusCode::InvalidArgument,
                    format!("Unsupported spatial predicate '{other}'"),
                ));
            }
        }

        Ok(EvaluateSpatialPredicateResponse {
            predicate: req.predicate,
            matched,
            distance_meters,
            bearing_degrees,
        })
    }
}

fn stats_to_proto(stats: CEPStreamStats) -> StreamStatItemProto {
    let windows = stats
        .windows
        .into_values()
        .map(|w| WindowStatItemProto {
            window_name: w.window_name,
            window_type: "sliding_time".to_string(),
            event_count: w.event_count as i32,
            aggregates: w.sums,
        })
        .collect();
    StreamStatItemProto {
        stream_id: stats.stream_id,
        total_events: stats.events_ingested as i32,
        windows,
        active_patterns: 0,
    }
}
