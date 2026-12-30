use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use cms_db::{DatabaseEngine, DatabaseHandle};
use serde::Serialize;

#[derive(Clone)]
struct HealthState {
    db: Arc<dyn DatabaseHandle>,
}

#[derive(Debug, Serialize)]
struct HealthBody {
    status: &'static str,
    database_engine: DatabaseEngine,
}

/// Liveness and readiness probes for Docker / Kubernetes host integration.
pub fn router(db: Arc<dyn DatabaseHandle>) -> Router {
    Router::new()
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
        .with_state(HealthState { db })
}

async fn liveness(State(state): State<HealthState>) -> (StatusCode, Json<HealthBody>) {
    (
        StatusCode::OK,
        Json(HealthBody {
            status: "ok",
            database_engine: state.db.engine(),
        }),
    )
}

async fn readiness(State(state): State<HealthState>) -> (StatusCode, Json<HealthBody>) {
    match state.db.health_check().await {
        Ok(()) => (
            StatusCode::OK,
            Json(HealthBody {
                status: "ready",
                database_engine: state.db.engine(),
            }),
        ),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(HealthBody {
                status: "degraded",
                database_engine: state.db.engine(),
            }),
        ),
    }
}
