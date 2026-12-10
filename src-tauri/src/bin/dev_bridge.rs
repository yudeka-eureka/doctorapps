use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::time::Duration;

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderValue, Method, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use doctorapps_lib::{
    models::{AppSettings, ProviderId, StreamChunkEvent},
    resolve_app_data_dir, AppState,
};
use futures_util::stream::Stream;
use serde::Deserialize;
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt as _};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};

#[derive(Clone)]
struct BridgeState {
    app: AppState,
    events_tx: broadcast::Sender<StreamChunkEvent>,
}

type ApiResult<T> = Result<Json<T>, ApiError>;

struct ApiError(String);

impl From<String> for ApiError {
    fn from(err: String) -> Self {
        Self(err)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let payload = serde_json::json!({
            "error": self.0,
            "message": self.0,
        });
        (StatusCode::BAD_REQUEST, Json(payload)).into_response()
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum UpdateSettingsReq {
    Wrapped { settings: AppSettings },
    Direct(AppSettings),
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateConversationReq {
    #[serde(default)]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdReq {
    id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IngestDocumentReq {
    filename: String,
    #[serde(alias = "bytes_base64")]
    bytes_base64: String,
    #[serde(default, alias = "conversation_id")]
    conversation_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PreviewPiiReq {
    text: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SendHealthMessageReq {
    #[serde(alias = "conversation_id")]
    conversation_id: String,
    #[serde(default)]
    content: String,
    provider: ProviderId,
    #[serde(default, alias = "attachment_ids")]
    attachment_ids: Vec<String>,
    #[serde(default, alias = "scrubbed_overrides")]
    scrubbed_overrides: Option<HashMap<String, String>>,
    #[serde(default = "default_true", alias = "use_scrubbed")]
    use_scrubbed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportDoctorBriefReq {
    #[serde(alias = "conversation_id")]
    conversation_id: String,
}

async fn handle_health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "service": "doctorapps-dev-bridge" }))
}

async fn handle_get_settings(State(state): State<BridgeState>) -> ApiResult<AppSettings> {
    Ok(Json(state.app.get_settings_core()?))
}

async fn handle_accept_terms(State(state): State<BridgeState>) -> ApiResult<AppSettings> {
    Ok(Json(state.app.accept_terms_core()?))
}

async fn handle_update_settings(
    State(state): State<BridgeState>,
    Json(req): Json<UpdateSettingsReq>,
) -> ApiResult<AppSettings> {
    let settings = match req {
        UpdateSettingsReq::Wrapped { settings } => settings,
        UpdateSettingsReq::Direct(settings) => settings,
    };
    Ok(Json(state.app.update_settings_core(settings)?))
}

async fn handle_check_providers(
    State(state): State<BridgeState>,
) -> ApiResult<Vec<doctorapps_lib::models::ProviderStatus>> {
    Ok(Json(state.app.check_providers_core().await?))
}

#[derive(Deserialize)]
struct ListProviderModelsReq {
    provider: ProviderId,
}

async fn handle_list_provider_models(
    State(state): State<BridgeState>,
    Json(req): Json<ListProviderModelsReq>,
) -> ApiResult<Vec<doctorapps_lib::models::ModelOption>> {
    Ok(Json(
        state.app.list_provider_models_core(req.provider).await?,
    ))
}

async fn handle_list_conversations(
    State(state): State<BridgeState>,
) -> ApiResult<Vec<doctorapps_lib::models::ConversationSummary>> {
    Ok(Json(state.app.list_conversations_core()?))
}

async fn handle_create_conversation(
    State(state): State<BridgeState>,
    body: Bytes,
) -> ApiResult<doctorapps_lib::models::ConversationDetail> {
    let title = if body.is_empty() {
        None
    } else {
        serde_json::from_slice::<CreateConversationReq>(&body)
            .map(|r| r.title)
            .unwrap_or(None)
    };
    Ok(Json(state.app.create_conversation_core(title)?))
}

async fn handle_get_conversation(
    State(state): State<BridgeState>,
    Json(req): Json<IdReq>,
) -> ApiResult<doctorapps_lib::models::ConversationDetail> {
    Ok(Json(state.app.get_conversation_core(&req.id)?))
}

async fn handle_delete_conversation(
    State(state): State<BridgeState>,
    Json(req): Json<IdReq>,
) -> ApiResult<()> {
    state.app.delete_conversation_core(&req.id)?;
    Ok(Json(()))
}

async fn handle_ingest_document(
    State(state): State<BridgeState>,
    Json(req): Json<IngestDocumentReq>,
) -> ApiResult<doctorapps_lib::models::DocumentAttachment> {
    let doc = state
        .app
        .ingest_document_core(req.filename, req.bytes_base64, req.conversation_id)
        .await?;
    Ok(Json(doc))
}

async fn handle_preview_pii(
    State(state): State<BridgeState>,
    Json(req): Json<PreviewPiiReq>,
) -> ApiResult<doctorapps_lib::models::ScrubResult> {
    Ok(Json(state.app.preview_pii_core(&req.text)?))
}

async fn handle_send_health_message(
    State(state): State<BridgeState>,
    Json(req): Json<SendHealthMessageReq>,
) -> ApiResult<doctorapps_lib::models::ChatMessage> {
    let tx = state.events_tx.clone();
    let msg = state
        .app
        .send_health_message_core(
            req.conversation_id,
            req.content,
            req.provider,
            req.attachment_ids,
            req.scrubbed_overrides,
            req.use_scrubbed,
            move |event| {
                let _ = tx.send(event);
            },
        )
        .await?;
    Ok(Json(msg))
}

async fn handle_export_doctor_brief(
    State(state): State<BridgeState>,
    Json(req): Json<ExportDoctorBriefReq>,
) -> ApiResult<serde_json::Value> {
    Ok(Json(
        state.app.export_doctor_brief_core(&req.conversation_id)?,
    ))
}

async fn handle_sse_events(
    State(state): State<BridgeState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(event) => serde_json::to_string(&event)
            .ok()
            .map(|json| Ok(Event::default().data(json))),
        Err(_) => None,
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("keep-alive"),
    )
}

fn build_cors_layer() -> CorsLayer {
    let allowed_origins = AllowOrigin::predicate(|origin: &HeaderValue, _| {
        let Ok(s) = origin.to_str() else {
            return false;
        };
        s.starts_with("http://localhost:")
            || s.starts_with("http://127.0.0.1:")
            || s == "http://localhost"
            || s == "http://127.0.0.1"
            || s.starts_with("tauri://")
            || s.starts_with("http://tauri.localhost")
    });

    CorsLayer::new()
        .allow_origin(allowed_origins)
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers(Any)
}

#[tokio::main]
async fn main() {
    let data_dir = resolve_app_data_dir();
    let app_state = AppState::init_at(&data_dir).unwrap_or_else(|err| {
        eprintln!(
            "Failed to initialize DoctorApps database in {:?}: {}",
            data_dir, err
        );
        std::process::exit(1);
    });

    let (events_tx, _) = broadcast::channel::<StreamChunkEvent>(512);
    let bridge_state = BridgeState {
        app: app_state,
        events_tx,
    };

    let app = Router::new()
        .route("/api/health", get(handle_health))
        .route("/api/events", get(handle_sse_events))
        .route("/api/get_settings", post(handle_get_settings))
        .route("/api/accept_terms", post(handle_accept_terms))
        .route("/api/update_settings", post(handle_update_settings))
        .route("/api/check_providers", post(handle_check_providers))
        .route(
            "/api/list_provider_models",
            post(handle_list_provider_models),
        )
        .route("/api/list_conversations", post(handle_list_conversations))
        .route("/api/create_conversation", post(handle_create_conversation))
        .route("/api/get_conversation", post(handle_get_conversation))
        .route("/api/delete_conversation", post(handle_delete_conversation))
        .route("/api/ingest_document", post(handle_ingest_document))
        .route("/api/preview_pii", post(handle_preview_pii))
        .route("/api/send_health_message", post(handle_send_health_message))
        .route("/api/export_doctor_brief", post(handle_export_doctor_brief))
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
        .layer(build_cors_layer())
        .with_state(bridge_state);

    let port: u16 = std::env::var("DOCTORAPPS_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(4321);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    println!(
        "DoctorApps local HTTP+SSE dev_bridge listening on http://{} (data dir: {:?})",
        addr, data_dir
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| {
            eprintln!("Failed to bind {}: {}", addr, err);
            std::process::exit(1);
        });

    if let Err(err) = axum::serve(listener, app).await {
        eprintln!("dev_bridge server error: {}", err);
        std::process::exit(1);
    }
}
