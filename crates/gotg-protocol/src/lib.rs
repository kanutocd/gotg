//! Versioned JSON message types shared by gotg clients and the server.
//!
//! Messages use a top-level numeric `version`; clients should reject versions
//! they do not support rather than guessing at a payload shape. This crate also
//! re-exports the player-view domain types used inside events.
//! The protocol currently accepts one exact version and does not negotiate
//! versions. Changes that old peers cannot decode require a protocol version
//! bump and coordinated server/client releases; unsupported versions are
//! rejected.
//!
//! # Example
//!
//! ```
//! use gotg_protocol::{ClientCommand, ClientMessage, Position, PROTOCOL_VERSION};
//! let message = ClientMessage {
//!     version: PROTOCOL_VERSION,
//!     command: ClientCommand::Move {
//!         from: Position { row: 2, col: 3 },
//!         to: Position { row: 3, col: 3 },
//!     },
//! };
//! let json = serde_json::to_string(&message)?;
//! assert_eq!(ClientMessage::decode(&json)?, message);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub use gotg_core::{
    ChallengeResult, GameOverReason, MaskedPiece, Piece, PieceId, Player, PlayerView, Position,
    PublicGameHistory, ViewGameState, ViewPiece, PUBLIC_GAME_HISTORY_VERSION, ROSTER,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current version used by client and server message envelopes.
///
/// Version 3 adds the redacted completed-match history event.
pub const PROTOCOL_VERSION: u16 = 3;

/// WebSocket close code: the room or reconnect token is not valid. Do not retry.
pub const CLOSE_INVALID_CREDENTIALS: u16 = 4001;
/// WebSocket close code: a newer connection took this seat. Do not retry.
pub const CLOSE_SEAT_TAKEN: u16 = 4002;
/// One piece and its destination in a player's submitted deployment.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DeploymentPiece {
    /// Rank being deployed.
    pub piece: Piece,
    /// Home-zone square for this piece.
    pub position: Position,
}
/// Request to create a room and choose which player moves first.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CreateRoomRequest {
    /// Must equal [`PROTOCOL_VERSION`].
    pub version: u16,
    /// Player who takes the first turn.
    pub first_player: Player,
}
/// Credentials returned after creating or joining a room.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RoomCredentials {
    /// Exact protocol version used by this room; versions are not negotiated.
    pub version: u16,
    /// Short room identifier shared with the opponent.
    pub room_code: String,
    /// Player side assigned to this connection.
    pub player: Player,
    /// Secret used to authenticate/re-establish the room connection.
    pub reconnect_token: String,
}
/// Public list of currently joinable room codes.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RoomListResponse {
    /// Protocol version of the response.
    pub version: u16,
    /// Room codes available to join.
    pub room_codes: Vec<String>,
}
/// Action sent by a client over the room transport.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientCommand {
    /// Submit the complete private deployment for the assigned player.
    Deploy { pieces: Vec<DeploymentPiece> },
    /// Move one piece to an adjacent square.
    Move { from: Position, to: Position },
    /// Offer a draw to the opponent.
    OfferDraw,
    /// Answer the opponent's pending draw offer.
    RespondDraw { accept: bool },
    /// Resign from the in-progress match.
    Resign,
}
/// Versioned client-to-server command envelope.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClientMessage {
    /// Must be supported by the receiver.
    pub version: u16,
    /// Requested action.
    pub command: ClientCommand,
}
/// Event sent from a room server to a client.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    /// The client should submit its deployment.
    DeploymentRequired,
    /// Server accepted this player's deployment.
    SetupAccepted,
    /// Waiting for the opponent to connect or finish setup.
    WaitingForOpponent,
    View {
        /// Redacted view for the receiving player; never contains enemy ranks.
        view: PlayerView,
    },
    ChallengeResolved {
        /// Public result, without either piece's hidden rank.
        result: ChallengeResult,
        /// IDs removed by the challenge.
        removed: Vec<PieceId>,
    },
    /// Replay history projected for the receiving player only.
    CompletedHistory {
        /// Redacted history whose `viewer` must match the receiving player.
        history: PublicGameHistory,
    },
    Error {
        /// Human-readable failure description.
        message: String,
    },
}
/// Versioned server-to-client event envelope.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ServerMessage {
    /// Version of the event format.
    pub version: u16,
    /// Event payload.
    pub event: ServerEvent,
}
impl ServerMessage {
    /// Wraps an event using the current [`PROTOCOL_VERSION`].
    pub fn new(event: ServerEvent) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            event,
        }
    }
}
#[derive(Debug, Error)]
pub enum ProtocolError {
    /// The envelope version differs from [`PROTOCOL_VERSION`].
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u16),
    /// The input could not be parsed as the expected JSON message.
    #[error("invalid JSON message: {0}")]
    Json(#[from] serde_json::Error),
}
impl ClientMessage {
    /// Decodes JSON and rejects messages with an unsupported protocol version.
    pub fn decode(json: &str) -> Result<Self, ProtocolError> {
        let message: Self = serde_json::from_str(json)?;
        if message.version != PROTOCOL_VERSION {
            return Err(ProtocolError::UnsupportedVersion(message.version));
        }
        Ok(message)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use gotg_core::{BoardState, Piece, PieceId, PlacedPiece, Player, ROSTER};

    fn board(black_roster: [Piece; 21]) -> BoardState {
        let mut pieces = Vec::new();
        for (side, owner) in [(0, Player::White), (1, Player::Black)] {
            let roster = if side == 0 { &ROSTER } else { &black_roster };
            for (i, piece) in roster.iter().enumerate() {
                pieces.push(PlacedPiece {
                    id: PieceId((side * 21 + i) as u32),
                    owner,
                    piece: *piece,
                    position: Position {
                        row: if side == 0 {
                            (i / 7) as u8
                        } else {
                            5 + (i / 7) as u8
                        },
                        col: (i % 7) as u8,
                    },
                })
            }
        }
        BoardState::setup(pieces, Player::White).expect("valid test setup")
    }

    #[test]
    fn opponent_deployment_does_not_change_serialized_player_view() {
        let mut alternate = ROSTER;
        alternate.rotate_left(3);
        let board_a = board(ROSTER);
        let board_b = board(alternate);
        let view_a = board_a.to_player_view(Player::White);
        let view_b = board_b.to_player_view(Player::White);
        let payload_a = serde_json::to_value(view_a).expect("serialize view");
        let payload_b = serde_json::to_value(view_b).expect("serialize view");
        assert_eq!(payload_a, payload_b);

        for piece in payload_a["pieces"].as_array().expect("pieces array") {
            if piece["owner"] == "Black" {
                assert_eq!(piece["piece"]["visibility"], "hidden");
                assert_eq!(piece["piece"]["piece"]["id"], piece["id"]);
                assert!(piece["piece"]["piece"].get("rank").is_none());
            } else {
                assert_eq!(piece["piece"]["visibility"], "visible");
            }
        }
    }

    #[test]
    fn client_messages_require_the_supported_version_and_round_trip() {
        let message = ClientMessage {
            version: PROTOCOL_VERSION,
            command: ClientCommand::Move {
                from: Position { row: 2, col: 4 },
                to: Position { row: 3, col: 4 },
            },
        };
        let encoded = serde_json::to_string(&message).expect("serialize message");
        assert_eq!(
            ClientMessage::decode(&encoded).expect("decode message"),
            message
        );
        assert!(matches!(
            ClientMessage::decode(r#"{"version":1,"command":{"type":"offer_draw"}}"#),
            Err(ProtocolError::UnsupportedVersion(1))
        ));
    }

    #[test]
    fn resignation_command_and_terminal_reason_round_trip_in_protocol_v3() {
        let command = ClientMessage {
            version: PROTOCOL_VERSION,
            command: ClientCommand::Resign,
        };
        let encoded = serde_json::to_string(&command).expect("serialize resignation");
        assert_eq!(
            ClientMessage::decode(&encoded).expect("decode resignation"),
            command
        );

        let terminal = ServerMessage::new(ServerEvent::View {
            view: PlayerView {
                version: 1,
                viewer: Player::White,
                state: ViewGameState::Finished(GameOverReason::Resigned {
                    player: Player::Black,
                }),
                pieces: Vec::new(),
            },
        });
        let encoded = serde_json::to_string(&terminal).expect("serialize terminal view");
        assert!(encoded.contains(r#""Resigned""#));
        assert_eq!(
            serde_json::from_str::<ServerMessage>(&encoded).expect("decode terminal view"),
            terminal
        );
    }

    #[test]
    fn server_events_are_wrapped_in_a_versioned_envelope() {
        let encoded = serde_json::to_value(ServerMessage::new(ServerEvent::DeploymentRequired))
            .expect("serialize server message");
        assert_eq!(encoded["version"], PROTOCOL_VERSION);
        assert_eq!(encoded["event"]["type"], "deployment_required");
    }

    #[test]
    fn completed_history_event_serializes_only_the_receivers_redacted_projection() {
        use gotg_core::{GameAction, GameRecorder, PlacedPiece};

        let placements = [Player::White, Player::Black]
            .into_iter()
            .flat_map(|owner| {
                ROSTER
                    .iter()
                    .enumerate()
                    .map(move |(piece_index, piece)| PlacedPiece {
                        id: PieceId(
                            (piece_index + usize::from(owner == Player::Black) * 21) as u32,
                        ),
                        owner,
                        piece: *piece,
                        position: Position {
                            row: if owner == Player::White {
                                (piece_index / 7) as u8
                            } else {
                                5 + (piece_index / 7) as u8
                            },
                            col: (piece_index % 7) as u8,
                        },
                    })
            })
            .collect();
        let mut recorder = GameRecorder::new(placements, Player::White).expect("valid setup");
        recorder
            .apply_action(GameAction::Resign {
                player: Player::Black,
            })
            .expect("resignation finishes the game");

        for viewer in [Player::White, Player::Black] {
            let history = recorder
                .record()
                .public_history(viewer)
                .expect("valid public history");
            let message = ServerMessage::new(ServerEvent::CompletedHistory { history });
            let encoded = serde_json::to_value(&message).expect("serialize completed history");
            let history_json = &encoded["event"]["history"];

            assert_eq!(encoded["version"], PROTOCOL_VERSION);
            assert_eq!(encoded["event"]["type"], "completed_history");
            assert_eq!(
                history_json["viewer"],
                serde_json::to_value(viewer).unwrap()
            );
            assert_eq!(history_json["events"].as_array().unwrap().len(), 1);
            assert!(history_json.get("initial_pieces").is_none());
            assert!(history_json.get("record").is_none());

            for snapshot in std::iter::once(&history_json["initial_view"])
                .chain(
                    history_json["events"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|event| &event["view"]),
                )
                .chain(std::iter::once(&history_json["final_view"]))
            {
                for piece in snapshot["pieces"].as_array().unwrap() {
                    if piece["owner"] != serde_json::to_value(viewer).unwrap() {
                        assert_eq!(piece["piece"]["visibility"], "hidden");
                        assert!(piece["piece"]["piece"].get("rank").is_none());
                    }
                }
            }

            let decoded: ServerMessage = serde_json::from_value(encoded).expect("decode event");
            assert_eq!(decoded, message);
        }
    }
}
