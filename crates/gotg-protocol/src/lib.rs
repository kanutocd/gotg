use gotg_core::{ChallengeResult, PieceId, Position};
pub use gotg_core::{MaskedPiece, PlayerView, ViewPiece};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const PROTOCOL_VERSION: u16 = 1;
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientCommand {
    Move { from: Position, to: Position },
    OfferDraw,
    RespondDraw { accept: bool },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ClientMessage {
    pub version: u16,
    pub command: ClientCommand,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    View {
        view: PlayerView,
    },
    ChallengeResolved {
        result: ChallengeResult,
        removed: Vec<PieceId>,
    },
    Error {
        message: String,
    },
}
#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u16),
    #[error("invalid JSON message: {0}")]
    Json(#[from] serde_json::Error),
}
impl ClientMessage {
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
    use gotg_core::{BoardState, Piece, PieceId, PlacedPiece, Player};

    const ROSTER: [Piece; 21] = [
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
            ClientMessage::decode(r#"{"version":999,"command":{"type":"offer_draw"}}"#),
            Err(ProtocolError::UnsupportedVersion(999))
        ));
    }
}
