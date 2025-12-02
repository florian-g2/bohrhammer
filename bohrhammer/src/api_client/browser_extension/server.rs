use crate::api_client::FetchResponseRaw;
use crate::ctrlc::CANCELLATION_TOKEN;
use anyhow::Error;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::sse::Event;
use axum::response::Sse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;
use std::sync::Arc;
use std::thread;
use std::thread::JoinHandle;
use tokio::net::TcpListener;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tokio::sync::Mutex;
use tokio_stream::wrappers::UnboundedReceiverStream;
use tokio_stream::{Stream, StreamExt};
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, CorsLayer};


#[derive(Serialize)]
pub struct RequestPayload {
    pub method: String,
    pub path: String,
}

struct RouterState {
    pub request_rx: Option<UnboundedReceiver<RequestPayload>>,
    pub response_tx_rx: UnboundedReceiver<tokio::sync::oneshot::Sender<FetchResponseRaw>>,
}


async fn get_request(
    State(state): State<Arc<Mutex<RouterState>>>
) -> Result<Sse<impl Stream<Item = Result<Event, axum::Error>>>, StatusCode> {
    let mut state = state.lock().await;
    let Some(request_rx) = state.request_rx.take() else {
        return Err(StatusCode::CONFLICT);
    };

    let stream = UnboundedReceiverStream::new(request_rx)
        .map(|payload| Event::default().json_data(payload));

    let sse = Sse::new(stream);

    Ok(sse)
}

async fn post_response(
    State(state): State<Arc<Mutex<RouterState>>>,
    Json(response_raw): Json<FetchResponseRaw>,
) -> Result<StatusCode, StatusCode> {
    let mut state = state.lock().await;
    let response_tx = match state.response_tx_rx.try_recv() {
        Ok(tx) => tx,
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };

    response_tx.send(response_raw).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(StatusCode::ACCEPTED)
}


pub async fn serve(request_rx: UnboundedReceiver<RequestPayload>, response_tx_rx: UnboundedReceiver<tokio::sync::oneshot::Sender<FetchResponseRaw>>) -> Result<(), Error> {
    let state = Arc::new(Mutex::new(RouterState {
        request_rx: Some(request_rx),
        response_tx_rx
    }));

    let cors = CorsLayer::new()
        .allow_methods(AllowMethods::any())
        .allow_origin(AllowOrigin::any())
        .allow_headers(AllowHeaders::any());

    let router = Router::new()
        .route("/requests", get(get_request))
        .route("/response", post(post_response))
        .layer(cors)
        .with_state(state);

    let listener = TcpListener::bind(("localhost", 5173)).await?;
    axum::serve(listener, router).with_graceful_shutdown(CANCELLATION_TOKEN.cancelled()).await?;
    Ok(())
}

pub fn start_server() -> Result<(
    UnboundedSender<RequestPayload>,
    UnboundedSender<tokio::sync::oneshot::Sender<FetchResponseRaw>>,
    JoinHandle<Result<(), Error>>
), Error> {
    let (request_tx, request_rx) = tokio::sync::mpsc::unbounded_channel();
    let (response_tx_tx, response_tx_rx) = tokio::sync::mpsc::unbounded_channel();

    let runtime = tokio::runtime::Builder::new_current_thread().enable_io().build()?;
    let handle = thread::spawn(move || runtime.block_on(serve(request_rx, response_tx_rx)));

    Ok((request_tx, response_tx_tx, handle))
}