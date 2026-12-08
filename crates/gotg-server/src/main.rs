use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::StreamExt;
use gotg_protocol::{
    ClientMessage, CreateRoomRequest, RoomListResponse, ServerEvent, ServerMessage,
    PROTOCOL_VERSION,
};
use gotg_server::RoomManager;
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::{net::TcpListener, sync::mpsc};

#[derive(Clone, Default)]
struct AppState {
    rooms: Arc<Mutex<RoomManager>>,
}

async fn health() -> impl IntoResponse {
    Json(json!({"status":"ok","service":"gotg-server","protocol_version":1}))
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
            Ok(credentials) => (StatusCode::CREATED, Json(credentials)).into_response(),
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
            Ok(credentials) => (StatusCode::CREATED, Json(credentials)).into_response(),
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
        let _ = send_event(
            &mut socket,
            ServerEvent::Error {
                message: "room or reconnect token is invalid".into(),
            },
        )
        .await;
        let _ = socket.close().await;
        return;
    };
    if send_event(&mut socket, initial_event).await.is_err() {
        disconnect(&state, &code, player, generation);
        return;
    }

    loop {
        tokio::select! {
            event = receiver.recv() => match event {
                Some(event) => if send_event(&mut socket, event).await.is_err() { break; },
                None => break,
            },
            incoming = socket.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    let message = match ClientMessage::decode(&text) {
                        Ok(message) => message,
                        Err(error) => {
                            if send_event(&mut socket, ServerEvent::Error { message: error.to_string() }).await.is_err() { break; }
                            continue;
                        }
                    };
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
    let address = std::env::var("GOTG_BIND").unwrap_or_else(|_| "0.0.0.0:3000".into());
    let listener = TcpListener::bind(address).await?;
    axum::serve(listener, app(AppState::default())).await?;
    Ok(())
}

fn app(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/rooms", get(list_rooms).post(create_room))
        .route("/rooms/:code/join", post(join_room))
        .route("/rooms/:code/ws", get(websocket))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::SinkExt;
    use gotg_core::{Piece, Player, Position};
    use gotg_protocol::{ClientCommand, DeploymentPiece, ViewGameState, PROTOCOL_VERSION};
    use tokio::{
        net::TcpListener,
        time::{timeout, Duration},
    };
    use tokio_tungstenite::{connect_async, tungstenite::Message as ClientWsMessage};

    const ARMY: [Piece; 21] = [
        Piece::General5Star,
        Piece::General4Star,
        Piece::General3Star,
        Piece::General2Star,
        Piece::General1Star,
        Piece::Colonel,
        Piece::LtColonel,
        Piece::Major,
        Piece::Captain,
        Piece::FirstLieutenant,
        Piece::SecondLieutenant,
        Piece::Sergeant,
        Piece::Private,
        Piece::Private,
        Piece::Private,
        Piece::Private,
        Piece::Private,
        Piece::Private,
        Piece::Spy,
        Piece::Spy,
        Piece::Flag,
    ];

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
}
