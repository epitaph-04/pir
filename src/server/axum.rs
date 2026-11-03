//! axum backend.

use super::handler::*;
use crate::compiled::CompiledStore;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    body::Bytes,
    Json, Router,
};
use std::sync::Arc;

async fn eval_handler(
    State(store): State<Arc<CompiledStore>>,
    Query(query): Query<EvalQuery>,
    body: Bytes,
) -> impl IntoResponse {
    let is_batch = query.batch.unwrap_or(false);

    if is_batch {
        let req: BatchRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e.to_string()}))).into_response(),
        };
        match handle_batch(&store, req) {
            Ok(resp) => (StatusCode::OK, Json(serde_json::to_value(resp).unwrap())).into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
        }
    } else {
        let req: EvalRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e.to_string()}))).into_response(),
        };
        match handle_eval(&store, req) {
            Ok(resp) => (StatusCode::OK, Json(serde_json::to_value(resp).unwrap())).into_response(),
            Err(e) => (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": e}))).into_response(),
        }
    }
}

async fn list_handler(State(store): State<Arc<CompiledStore>>) -> impl IntoResponse {
    Json(handle_list(&store))
}

async fn health_handler(State(store): State<Arc<CompiledStore>>) -> impl IntoResponse {
    Json(handle_health(&store))
}

pub async fn run(store: Arc<CompiledStore>, host: &str, port: u16, _workers: usize) -> std::io::Result<()> {
    let app = Router::new()
        .route("/v1/eval", post(eval_handler))
        .route("/v1/policies", get(list_handler))
        .route("/health", get(health_handler))
        .with_state(store);

    let addr = format!("{host}:{port}");
    eprintln!("pir-server (axum) listening on {addr}");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app)
        .await
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))
}
