//! actix-web backend.

use super::handler::*;
use crate::compiled::CompiledStore;
use actix_web::{web, App, HttpServer, HttpResponse};
use std::sync::Arc;

async fn eval_handler(
    store: web::Data<Arc<CompiledStore>>,
    query: web::Query<EvalQuery>,
    body: web::Bytes,
) -> HttpResponse {
    let is_batch = query.batch.unwrap_or(false);

    if is_batch {
        let req: BatchRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => return HttpResponse::BadRequest().json(ErrorResponse { error: e.to_string() }),
        };
        match handle_batch(&store, req) {
            Ok(resp) => HttpResponse::Ok().json(resp),
            Err(e) => HttpResponse::BadRequest().json(ErrorResponse { error: e }),
        }
    } else {
        let req: EvalRequest = match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => return HttpResponse::BadRequest().json(ErrorResponse { error: e.to_string() }),
        };
        match handle_eval(&store, req) {
            Ok(resp) => HttpResponse::Ok().json(resp),
            Err(e) => HttpResponse::BadRequest().json(ErrorResponse { error: e }),
        }
    }
}

async fn list_handler(store: web::Data<Arc<CompiledStore>>) -> HttpResponse {
    HttpResponse::Ok().json(handle_list(&store))
}

async fn health_handler(store: web::Data<Arc<CompiledStore>>) -> HttpResponse {
    HttpResponse::Ok().json(handle_health(&store))
}

pub async fn run(store: Arc<CompiledStore>, host: &str, port: u16, workers: usize) -> std::io::Result<()> {
    let store_data = web::Data::new(store);

    eprintln!("pir-server (actix-web) listening on {host}:{port} with {workers} workers");

    HttpServer::new(move || {
        App::new()
            .app_data(store_data.clone())
            .app_data(web::PayloadConfig::default().limit(64 * 1024 * 1024))
            .app_data(web::JsonConfig::default().limit(64 * 1024 * 1024))
            .route("/v1/eval", web::post().to(eval_handler))
            .route("/v1/policies", web::get().to(list_handler))
            .route("/health", web::get().to(health_handler))
    })
    .workers(workers)
    .backlog(4096)
    .keep_alive(std::time::Duration::from_secs(75))
    .bind((host, port))?
    .run()
    .await
}
