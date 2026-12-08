pub use gotg_core::{MaskedPiece, PlayerView, ViewPiece};
use gotg_core::{PieceId, Position};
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
        result: gotg_core::ChallengeResult,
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
    use gotg_core::{BoardState, Piece, PieceId, PlacedPiece, Player, Position};
    #[test]
    fn serialization_hides_enemy_ranks() {
        let roster = [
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
        let mut pieces = Vec::new();
        for (side, owner) in [(0, Player::White), (1, Player::Black)] {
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
        let board = BoardState::setup(pieces, Player::White).expect("valid test setup");
        let payload =
            serde_json::to_string(&board.to_player_view(Player::White)).expect("serialize view");
        assert_eq!(payload.matches("General5Star").count(), 1);
        assert_eq!(payload.matches("Flag").count(), 1);
        assert_eq!(payload.matches("\"hidden\"").count(), 21);
    }
}
