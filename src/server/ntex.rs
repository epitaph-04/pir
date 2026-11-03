//! ntex backend.

use super::handler::*;
use crate::compiled::CompiledStore;
use ntex::web::{self, App, HttpResponse};
use std::sync::Arc;

#[derive(serde::Deserialize)]
struct NtexQuery {
    #[serde(default)]
    batch: Option<bool>,
}

async fn eval_handler(
    store: web::types::State<Arc<CompiledStore>>,
    query: web::types::Query<NtexQuery>,
    body: web::types::Json<serde_json::Value>,
) -> HttpResponse {
    let is_batch = query.batch.unwrap_or(false);
    let body = body.into_inner();

    if is_batch {
        let req: BatchRequest = match serde_json::from_value(body) {
            Ok(r) => r,
            Err(e) => return HttpResponse::BadRequest().json(&ErrorResponse { error: e.to_string() }),
        };
        match handle_batch(&store, req) {
            Ok(resp) => HttpResponse::Ok().json(&resp),
            Err(e) => HttpResponse::BadRequest().json(&ErrorResponse { error: e }),
        }
    } else {
        let req: EvalRequest = match serde_json::from_value(body) {
            Ok(r) => r,
            Err(e) => return HttpResponse::BadRequest().json(&ErrorResponse { error: e.to_string() }),
        };
        match handle_eval(&store, req) {
            Ok(resp) => HttpResponse::Ok().json(&resp),
            Err(e) => HttpResponse::BadRequest().json(&ErrorResponse { error: e }),
        }
    }
}

async fn list_handler(store: web::types::State<Arc<CompiledStore>>) -> HttpResponse {
    HttpResponse::Ok().json(&handle_list(&store))
}

async fn health_handler(store: web::types::State<Arc<CompiledStore>>) -> HttpResponse {
    HttpResponse::Ok().json(&handle_health(&store))
}

pub async fn run(store: Arc<CompiledStore>, host: String, port: u16, workers: usize) -> std::io::Result<()> {
    let addr = format!("{host}:{port}");
    eprintln!("pir-server (ntex) listening on {addr} with {workers} workers");

    web::HttpServer::new(move || {
        App::new()
            .state(store.clone())
            .route("/v1/eval", web::post().to(eval_handler))
            .route("/v1/policies", web::get().to(list_handler))
            .route("/health", web::get().to(health_handler))
    })
    .workers(workers)
    .backlog(4096)
    .bind(&addr)?
    .run()
    .await
}
