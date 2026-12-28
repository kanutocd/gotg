use axum::{
    body::Body,
    extract::{
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderValue, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use gotg_protocol::{
    ClientMessage, CreateRoomRequest, RoomListResponse, ServerEvent, ServerMessage,
    CLOSE_INVALID_CREDENTIALS, PROTOCOL_VERSION,
};
use gotg_server::RoomManager;
use serde::Deserialize;
use serde_json::json;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::mpsc,
    time::{interval_at, Instant},
};

#[derive(Clone)]
struct AppState {
    rooms: Arc<Mutex<RoomManager>>,
    verbose: bool,
    cors_origins: Vec<String>,
    /// How often idle sockets are pinged; two unanswered pings drop the socket.
    ping_interval: Duration,
}

const PING_INTERVAL: Duration = Duration::from_secs(20);

impl Default for AppState {
    fn default() -> Self {
        Self {
            rooms: Arc::default(),
            verbose: false,
            cors_origins: vec!["*".into()],
            ping_interval: PING_INTERVAL,
        }
    }
}

fn verbose(state: &AppState, message: impl std::fmt::Display) {
    if state.verbose {
        eprintln!("[gotg-server] {message}");
    }
}

async fn health() -> impl IntoResponse {
    Json(json!({"status":"ok","service":"gotg-server","protocol_version":PROTOCOL_VERSION}))
}

async fn cors(State(state): State<AppState>, request: Request<Body>, next: Next) -> Response {
    let origin = request.headers().get(header::ORIGIN).cloned();
    if request.method() == axum::http::Method::OPTIONS {
        let mut response = StatusCode::NO_CONTENT.into_response();
        add_cors_headers(response.headers_mut(), origin.as_ref(), &state.cors_origins);
        return response;
    }
    let mut response = next.run(request).await;
    add_cors_headers(response.headers_mut(), origin.as_ref(), &state.cors_origins);
    response
}

fn add_cors_headers(
    headers: &mut axum::http::HeaderMap,
    origin: Option<&HeaderValue>,
    allowed_origins: &[String],
) {
    let allowed_origin = if allowed_origins.iter().any(|allowed| allowed == "*") {
        Some(HeaderValue::from_static("*"))
    } else {
        origin
            .filter(|origin| {
                origin
                    .to_str()
                    .is_ok_and(|origin| allowed_origins.iter().any(|allowed| allowed == origin))
            })
            .cloned()
    };
    let Some(allowed_origin) = allowed_origin else {
        return;
    };
    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, allowed_origin);
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type"),
    );
    if !allowed_origins.iter().any(|allowed| allowed == "*") {
        headers.insert(header::VARY, HeaderValue::from_static("Origin"));
    }
}

async fn list_rooms(State(state): State<AppState>) -> Response {
    match state.rooms.lock() {
        Ok(mut rooms) => Json(RoomListResponse {
            version: PROTOCOL_VERSION,
            room_codes: rooms.room_codes(),
        })
        .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn create_room(
    State(state): State<AppState>,
    Json(request): Json<CreateRoomRequest>,
) -> Response {
    match state.rooms.lock() {
        Ok(mut rooms) => match rooms.create(request) {
            Ok(credentials) => {
                verbose(
                    &state,
                    format!(
                        "created room {} for {:?}",
                        credentials.room_code, credentials.player
                    ),
                );
                (StatusCode::CREATED, Json(credentials)).into_response()
            }
            Err(gotg_server::RoomError::UnsupportedVersion) => {
                StatusCode::BAD_REQUEST.into_response()
            }
            Err(gotg_server::RoomError::Full) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn join_room(Path(code): Path<String>, State(state): State<AppState>) -> Response {
    match state.rooms.lock() {
        Ok(mut rooms) => match rooms.join(&code) {
            Ok(credentials) => {
                verbose(
                    &state,
                    format!(
                        "player {:?} joined room {}",
                        credentials.player, credentials.room_code
                    ),
                );
                (StatusCode::CREATED, Json(credentials)).into_response()
            }
            Err(gotg_server::RoomError::NotFound) => StatusCode::NOT_FOUND.into_response(),
            Err(gotg_server::RoomError::Full) => StatusCode::CONFLICT.into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
struct WsCredentials {
    token: String,
}

async fn websocket(
    Path(code): Path<String>,
    Query(credentials): Query<WsCredentials>,
    State(state): State<AppState>,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade
        .max_message_size(16 * 1024)
        .max_frame_size(16 * 1024)
        .on_upgrade(move |socket| serve_socket(socket, state, code, credentials.token))
        .into_response()
}

async fn serve_socket(mut socket: WebSocket, state: AppState, code: String, token: String) {
    let (sender, mut receiver) = mpsc::channel::<ServerEvent>(64);
    let connection = match state.rooms.lock() {
        Ok(mut rooms) => rooms.connect(&code, &token, sender),
        Err(_) => return,
    };
    let Ok((player, generation, initial_event)) = connection else {
        verbose(
            &state,
            format!("rejected WebSocket connection for room {code}"),
        );
        let _ = send_event(
            &mut socket,
            ServerEvent::Error {
                message: "room or reconnect token is invalid".into(),
            },
        )
        .await;
        close_with(&mut socket, CLOSE_INVALID_CREDENTIALS).await;
        return;
    };
    verbose(
        &state,
        format!("player {player:?} connected to room {code}"),
    );
    if send_event(&mut socket, initial_event).await.is_err() {
        disconnect(&state, &code, player, generation);
        return;
    }

    let mut ping = interval_at(Instant::now() + state.ping_interval, state.ping_interval);
    let mut unanswered = 0;
    loop {
        tokio::select! {
            _ = ping.tick() => {
                if unanswered >= 2 || socket.send(Message::Ping(Vec::new())).await.is_err() { break; }
                unanswered += 1;
            }
            event = receiver.recv() => match event {
                Some(event) => {
                    verbose(&state, format!("room {code} sent {} to {player:?}", event_name(&event)));
                    if send_event(&mut socket, event).await.is_err() { break; }
                },
                None => {
                    let reason = state
                        .rooms
                        .lock()
                        .ok()
                        .and_then(|rooms| rooms.close_code(&code, player, generation));
                    if let Some(reason) = reason {
                        close_with(&mut socket, reason).await;
                    }
                    break;
                }
            },
            incoming = socket.next() => match incoming.inspect(|_| unanswered = 0) {
                Some(Ok(Message::Text(text))) => {
                    let message = match ClientMessage::decode(&text) {
                        Ok(message) => message,
                        Err(error) => {
                            if send_event(&mut socket, ServerEvent::Error { message: error.to_string() }).await.is_err() { break; }
                            continue;
                        }
                    };
                    verbose(&state, format!("room {code} received {} from {player:?}", command_name(&message.command)));
                    let events = match state.rooms.lock() {
                        Ok(mut rooms) => rooms.submit(&code, player, generation, message),
                        Err(_) => break,
                    };
                    match events {
                        Ok(events) => if let Ok(mut rooms) = state.rooms.lock() { rooms.send_events(&code, events); },
                        Err(error) => if send_event(&mut socket, ServerEvent::Error { message: error.to_string() }).await.is_err() { break; },
                    }
                }
                Some(Ok(Message::Ping(bytes))) => if socket.send(Message::Pong(bytes)).await.is_err() { break; },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(Message::Binary(_))) | Some(Ok(Message::Pong(_))) => {},
            }
        }
    }
    disconnect(&state, &code, player, generation);
    verbose(
        &state,
        format!("player {player:?} disconnected from room {code}"),
    );
}

async fn close_with(socket: &mut WebSocket, code: u16) {
    let frame = CloseFrame {
        code,
        reason: "".into(),
    };
    let _ = socket.send(Message::Close(Some(frame))).await;
}

fn command_name(command: &gotg_protocol::ClientCommand) -> &'static str {
    match command {
        gotg_protocol::ClientCommand::Deploy { .. } => "deploy",
        gotg_protocol::ClientCommand::Move { .. } => "move",
        gotg_protocol::ClientCommand::OfferDraw => "offer_draw",
        gotg_protocol::ClientCommand::RespondDraw { .. } => "respond_draw",
        gotg_protocol::ClientCommand::Resign => "resign",
    }
}

fn event_name(event: &ServerEvent) -> &'static str {
    match event {
        ServerEvent::DeploymentRequired => "deployment_required",
        ServerEvent::SetupAccepted => "setup_accepted",
        ServerEvent::WaitingForOpponent => "waiting_for_opponent",
        ServerEvent::View { .. } => "player_view",
        ServerEvent::ChallengeResolved { .. } => "challenge_resolved",
        ServerEvent::CompletedHistory { .. } => "completed_history",
        ServerEvent::Error { .. } => "error",
    }
}

async fn send_event(socket: &mut WebSocket, event: ServerEvent) -> Result<(), ()> {
    let text = serde_json::to_string(&ServerMessage::new(event)).map_err(|_| ())?;
    socket.send(Message::Text(text)).await.map_err(|_| ())
}

fn disconnect(state: &AppState, code: &str, player: gotg_core::Player, generation: u64) {
    if let Ok(mut rooms) = state.rooms.lock() {
        rooms.disconnect(code, player, generation);
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = ServerConfig::from_env_and_args()?;
    let address = config.bind_address;
    if config.verbose {
        eprintln!("[gotg-server] listening on {address}");
    }
    let listener = TcpListener::bind(address).await?;
    axum::serve(
        listener,
        app(AppState {
            verbose: config.verbose,
            cors_origins: config.cors_origins,
            ..AppState::default()
        }),
    )
    .await?;
    Ok(())
}

struct ServerConfig {
    bind_address: String,
    verbose: bool,
    cors_origins: Vec<String>,
}

impl ServerConfig {
    fn from_env_and_args() -> anyhow::Result<Self> {
        let mut bind_address = std::env::var("GOTG_BIND").unwrap_or_else(|_| "0.0.0.0:3000".into());
        let mut verbose = std::env::var("VERBOSE").is_ok_and(|value| value == "1");
        let mut cors_origins = std::env::var("GOTG_CORS_ORIGINS")
            .ok()
            .map(|origins| parse_origins(&origins))
            .transpose()?
            .unwrap_or_else(|| vec!["*".into()]);
        let mut cors_origins_overridden = false;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--bind" | "-b" => {
                    bind_address = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("missing address after {arg}"))?;
                }
                "--verbose" => verbose = true,
                "--cors-origin" => {
                    let origin = args
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("missing origin after {arg}"))?;
                    if !cors_origins_overridden {
                        cors_origins.clear();
                        cors_origins_overridden = true;
                    }
                    cors_origins.push(origin);
                }
                "--help" | "-h" => {
                    println!(
                    "gotg-server [--bind ADDRESS] [--verbose] [--cors-origin ORIGIN ...]\nEnvironment: GOTG_BIND (default 0.0.0.0:3000), VERBOSE=1, GOTG_CORS_ORIGINS (comma-separated; default *)"
                );
                    std::process::exit(0);
                }
                other => anyhow::bail!("unknown argument: {other}"),
            }
        }
        Ok(Self {
            bind_address,
            verbose,
            cors_origins,
        })
    }
}

fn parse_origins(value: &str) -> anyhow::Result<Vec<String>> {
    let origins: Vec<_> = value
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(str::to_owned)
        .collect();
    if origins.is_empty() {
        anyhow::bail!("GOTG_CORS_ORIGINS must contain at least one origin");
    }
    Ok(origins)
}

fn app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/rooms", get(list_rooms).post(create_room))
        .route("/rooms/:code/join", post(join_room))
        .route("/rooms/:code/ws", get(websocket))
        .layer(middleware::from_fn_with_state(state.clone(), cors))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use gotg_core::{Player, Position, ROSTER as ARMY};
    use gotg_protocol::{ClientCommand, DeploymentPiece, ViewGameState, PROTOCOL_VERSION};
    use tokio::{net::TcpListener, time::timeout};
    use tokio_tungstenite::{connect_async, tungstenite::Message as ClientWsMessage};

    #[tokio::test]
    async fn health_reports_the_current_protocol_version() {
        let response = health().await.into_response();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("read health response");
        let payload: serde_json::Value =
            serde_json::from_slice(&body).expect("decode health response");

        assert_eq!(payload["protocol_version"], PROTOCOL_VERSION);
    }

    #[test]
    fn browser_cors_headers_allow_json_room_requests() {
        let origin = HeaderValue::from_static("http://browser.local:8000");
        let allowed = vec!["http://browser.local:8000".to_owned()];
        let mut headers = axum::http::HeaderMap::new();
        add_cors_headers(&mut headers, Some(&origin), &allowed);
        assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
        assert!(headers[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .expect("allow methods")
            .contains("POST"));
        assert_eq!(
            headers[header::ACCESS_CONTROL_ALLOW_HEADERS],
            "content-type"
        );

        headers.clear();
        let rejected = HeaderValue::from_static("http://unlisted.local:8000");
        add_cors_headers(&mut headers, Some(&rejected), &allowed);
        assert!(!headers.contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));
        assert_eq!(
            parse_origins("http://one.local, http://two.local").expect("parse origins"),
            ["http://one.local", "http://two.local"]
        );
    }

    fn deployment(player: Player) -> Vec<DeploymentPiece> {
        ARMY.iter()
            .enumerate()
            .map(|(index, piece)| DeploymentPiece {
                piece: *piece,
                position: Position {
                    row: if player == Player::White {
                        (index / 7) as u8
                    } else {
                        5 + (index / 7) as u8
                    },
                    col: (index % 7) as u8,
                },
            })
            .collect()
    }

    async fn read_event(
        socket: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    ) -> ServerMessage {
        let frame = timeout(Duration::from_secs(3), socket.next())
            .await
            .expect("server event timeout")
            .expect("socket closed")
            .expect("websocket frame");
        let text = frame.into_text().expect("text event");
        serde_json::from_str(&text).expect("versioned event")
    }

    async fn send_command(
        socket: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        command: ClientCommand,
    ) {
        let message = ClientMessage {
            version: PROTOCOL_VERSION,
            command,
        };
        let text = serde_json::to_string(&message).expect("client command JSON");
        socket
            .send(ClientWsMessage::Text(text))
            .await
            .expect("send command");
    }

    #[tokio::test]
    async fn websocket_matchmaking_deployment_and_turns_use_redacted_versioned_views() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .expect("create room");
        let black = manager.join(&white.room_code).expect("join room");
        let state = AppState {
            rooms: Arc::new(Mutex::new(manager)),
            verbose: false,
            cors_origins: vec!["*".into()],
            ..AppState::default()
        };
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let address = listener.local_addr().expect("test listener address");
        let task = tokio::spawn(async move {
            axum::serve(listener, app(state))
                .await
                .expect("test server");
        });
        let url =
            |token: &str| format!("ws://{address}/rooms/{}/ws?token={token}", white.room_code);
        let (mut white_socket, _) = connect_async(url(&white.reconnect_token))
            .await
            .expect("white websocket");
        let (mut black_socket, _) = connect_async(url(&black.reconnect_token))
            .await
            .expect("black websocket");
        assert_eq!(
            read_event(&mut white_socket).await.event,
            ServerEvent::DeploymentRequired
        );
        assert_eq!(
            read_event(&mut black_socket).await.event,
            ServerEvent::DeploymentRequired
        );

        send_command(
            &mut white_socket,
            ClientCommand::Deploy {
                pieces: deployment(Player::White),
            },
        )
        .await;
        assert_eq!(
            read_event(&mut white_socket).await.event,
            ServerEvent::WaitingForOpponent
        );
        assert_eq!(
            read_event(&mut black_socket).await.event,
            ServerEvent::DeploymentRequired
        );
        send_command(
            &mut black_socket,
            ClientCommand::Deploy {
                pieces: deployment(Player::Black),
            },
        )
        .await;
        let white_view = read_event(&mut white_socket).await;
        let black_view = read_event(&mut black_socket).await;
        assert_eq!(white_view.version, PROTOCOL_VERSION);
        assert!(
            matches!(white_view.event, ServerEvent::View { ref view } if view.viewer == Player::White && view.pieces.iter().filter(|p|p.owner==Player::Black).all(|p|matches!(p.piece,gotg_core::MaskedPiece::Hidden{..})))
        );
        assert!(
            matches!(black_view.event, ServerEvent::View { ref view } if view.viewer == Player::Black && view.pieces.iter().filter(|p|p.owner==Player::White).all(|p|matches!(p.piece,gotg_core::MaskedPiece::Hidden{..})))
        );

        send_command(
            &mut white_socket,
            ClientCommand::Move {
                from: Position { row: 0, col: 6 },
                to: Position { row: 0, col: 7 },
            },
        )
        .await;
        assert!(
            matches!(read_event(&mut white_socket).await.event,ServerEvent::View{view} if matches!(view.state,ViewGameState::InProgress{turn:Player::Black,..}))
        );
        assert!(
            matches!(read_event(&mut black_socket).await.event,ServerEvent::View{view} if matches!(view.state,ViewGameState::InProgress{turn:Player::Black,..}))
        );

        let (mut rejected_socket, _) = connect_async(url("invalid-token"))
            .await
            .expect("websocket upgrade precedes token validation");
        assert!(matches!(
            read_event(&mut rejected_socket).await.event,
            ServerEvent::Error { .. }
        ));

        task.abort();
    }

    async fn serve(state: AppState) -> std::net::SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app(state)).await });
        address
    }

    /// Reads until the socket ends and returns the close code, if one was sent.
    async fn close_code<S>(socket: &mut S) -> Option<u16>
    where
        S: StreamExt<Item = Result<ClientWsMessage, tokio_tungstenite::tungstenite::Error>> + Unpin,
    {
        timeout(Duration::from_secs(3), async {
            while let Some(Ok(message)) = socket.next().await {
                if let ClientWsMessage::Close(frame) = message {
                    return frame.map(|frame| frame.code.into());
                }
            }
            None
        })
        .await
        .expect("socket should end")
    }

    #[tokio::test]
    async fn sockets_close_with_a_reason_and_silent_peers_are_dropped() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .unwrap();
        let rooms = Arc::new(Mutex::new(manager));
        let address = serve(AppState {
            rooms: Arc::clone(&rooms),
            ping_interval: Duration::from_millis(100),
            ..AppState::default()
        })
        .await;
        let url =
            |token: &str| format!("ws://{address}/rooms/{}/ws?token={token}", white.room_code);

        let (mut rejected, _) = connect_async(url("wrong")).await.unwrap();
        assert_eq!(close_code(&mut rejected).await, Some(4001));

        let (mut first, _) = connect_async(url(&white.reconnect_token)).await.unwrap();
        timeout(Duration::from_secs(1), first.next()).await.unwrap();
        let (mut second, _) = connect_async(url(&white.reconnect_token)).await.unwrap();
        assert_eq!(close_code(&mut first).await, Some(4002));

        // Not reading means no pongs, so the server gives up on the socket.
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(close_code(&mut second).await, None);
    }
}
