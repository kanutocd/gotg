use axum::{extract::State, response::IntoResponse, routing::get, Json, Router};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

#[derive(Clone, Default)]
struct AppState {
    rooms: Arc<Mutex<Vec<String>>>,
}
async fn health() -> impl IntoResponse {
    Json(json!({"status":"ok","service":"gotg-server","protocol_version":1}))
}
async fn rooms(State(state): State<AppState>) -> impl IntoResponse {
    match state.rooms.lock() {
        Ok(rooms) => Json(json!({"rooms":*rooms})),
        Err(_) => Json(json!({"error":"room state unavailable"})),
    }
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let app = Router::new()
        .route("/health", get(health))
        .route("/rooms", get(rooms))
        .with_state(AppState::default());
    let listener = TcpListener::bind("127.0.0.1:3000").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
