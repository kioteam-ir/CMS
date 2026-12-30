use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use cms_db::{DatabaseEngine, DatabaseHandle};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

#[derive(Clone)]
struct HealthState {
    db: Arc<dyn DatabaseHandle>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct HealthBody {
    #[schema(example = "ok")]
    pub status: &'static str,
    #[schema(value_type = String, example = "postgres")]
    pub database_engine: DatabaseEngine,
}

#[derive(OpenApi)]
#[openapi(paths(liveness, readiness), components(schemas(HealthBody)))]
pub struct HealthApiDoc;

/// Liveness and readiness probes for Docker / Kubernetes host integration.
pub fn router(db: Arc<dyn DatabaseHandle>) -> Router {
    Router::new()
        .route("/health/live", get(liveness))
        .route("/health/ready", get(readiness))
        .with_state(HealthState { db })
}

/// Process liveness probe for container orchestrators.
#[utoipa::path(
    get,
    path = "/health/live",
    tag = "System / Health",
    responses(
        (status = 200, description = "Server process is alive", body = HealthBody)
    )
)]
async fn liveness(State(state): State<HealthState>) -> (StatusCode, Json<HealthBody>) {
    (
        StatusCode::OK,
        Json(HealthBody {
            status: "ok",
            database_engine: state.db.engine(),
        }),
    )
}

/// Readiness probe checking connectivity to the host application's database.
#[utoipa::path(
    get,
    path = "/health/ready",
    tag = "System / Health",
    responses(
        (status = 200, description = "Connected to host database", body = HealthBody),
        (status = 503, description = "Host database check failed", body = HealthBody)
    )
)]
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
