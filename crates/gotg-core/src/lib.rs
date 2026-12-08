use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

pub const ROWS: u8 = 8;
pub const COLS: u8 = 9;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum Player {
    White,
    Black,
}
impl Player {
    pub fn opponent(self) -> Self {
        match self {
            Self::White => Self::Black,
            Self::Black => Self::White,
        }
    }
    fn home(self, row: u8) -> bool {
        match self {
            Self::White => row <= 2,
            Self::Black => row >= 5,
        }
    }
    fn goal(self) -> u8 {
        match self {
            Self::White => 7,
            Self::Black => 0,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct PieceId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct Position {
    pub row: u8,
    pub col: u8,
}
impl Position {
    pub fn new(row: u8, col: u8) -> Option<Self> {
        (row < ROWS && col < COLS).then_some(Self { row, col })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum Piece {
    General5Star,
    General4Star,
    General3Star,
    General2Star,
    General1Star,
    Colonel,
    LtColonel,
    Major,
    Captain,
    FirstLieutenant,
    SecondLieutenant,
    Sergeant,
    Private,
    Spy,
    Flag,
}
impl Piece {
    fn order(self) -> Option<u8> {
        match self {
            Self::General5Star => Some(13),
            Self::General4Star => Some(12),
            Self::General3Star => Some(11),
            Self::General2Star => Some(10),
            Self::General1Star => Some(9),
            Self::Colonel => Some(8),
            Self::LtColonel => Some(7),
            Self::Major => Some(6),
            Self::Captain => Some(5),
            Self::FirstLieutenant => Some(4),
            Self::SecondLieutenant => Some(3),
            Self::Sergeant => Some(2),
            Self::Private => Some(1),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ChallengeResult {
    AttackerWins,
    DefenderWins,
    BothEliminated,
}
pub fn resolve_challenge(attacker: Piece, defender: Piece) -> ChallengeResult {
    use ChallengeResult::*;
    use Piece::*;
    match (attacker, defender) {
        (Flag, Flag) => AttackerWins,
        (Flag, _) => DefenderWins,
        (_, Flag) => AttackerWins,
        (Spy, Spy) => BothEliminated,
        (Spy, Private) => DefenderWins,
        (Private, Spy) => AttackerWins,
        (Spy, _) => AttackerWins,
        (_, Spy) => DefenderWins,
        _ => match (attacker.order(), defender.order()) {
            (Some(a), Some(d)) if a > d => AttackerWins,
            (Some(a), Some(d)) if a < d => DefenderWins,
            _ => BothEliminated,
        },
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PlacedPiece {
    pub id: PieceId,
    pub owner: Player,
    pub piece: Piece,
    pub position: Position,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "visibility", content = "piece", rename_all = "snake_case")]
pub enum MaskedPiece {
    Visible(Piece),
    Hidden,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ViewPiece {
    pub id: PieceId,
    pub owner: Player,
    pub position: Position,
    pub piece: MaskedPiece,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    pub version: u16,
    pub viewer: Player,
    pub state: GameState,
    pub pieces: Vec<ViewPiece>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GameOverReason {
    FlagCaptured { winner: Player },
    FlagReachedEnd { winner: Player },
    Draw,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GameState {
    Setup,
    InProgress {
        turn: Player,
        pending_draw: Option<Player>,
        flag_grace: Option<Player>,
    },
    Finished(GameOverReason),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoardState {
    pieces: BTreeMap<PieceId, PlacedPiece>,
    state: GameState,
}
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum GameError {
    #[error("setup must contain exactly the prescribed roster for both players")]
    InvalidRoster,
    #[error("piece is outside its owner's home zone or a square is occupied")]
    InvalidSetupPosition,
    #[error("game is not accepting this action")]
    InvalidState,
    #[error("piece does not belong to the active player")]
    NotYourTurn,
    #[error("destination must be one orthogonal square away")]
    IllegalMove,
    #[error("destination is occupied by a friendly piece")]
    FriendlyOccupied,
    #[error("no piece exists at the source square")]
    EmptySource,
    #[error("draw offer is absent or was made by the responding player")]
    InvalidDrawResponse,
    #[error("destination is outside the board")]
    OutOfBounds,
}
impl BoardState {
    pub fn setup(placements: Vec<PlacedPiece>, first: Player) -> Result<Self, GameError> {
        let mut counts: BTreeMap<(Player, Piece), usize> = BTreeMap::new();
        let mut ids = BTreeMap::new();
        let mut squares = std::collections::BTreeSet::new();
        for p in placements {
            if p.position.row >= ROWS
                || p.position.col >= COLS
                || !p.owner.home(p.position.row)
                || !squares.insert(p.position)
                || ids.insert(p.id, p.clone()).is_some()
            {
                return Err(GameError::InvalidSetupPosition);
            }
            *counts.entry((p.owner, p.piece)).or_default() += 1;
        }
        for player in [Player::White, Player::Black] {
            for (piece, n) in roster() {
                if counts.get(&(player, piece)).copied().unwrap_or(0) != n {
                    return Err(GameError::InvalidRoster);
                }
            }
        }
        Ok(Self {
            pieces: ids,
            state: GameState::InProgress {
                turn: first,
                pending_draw: None,
                flag_grace: None,
            },
        })
    }
    pub fn state(&self) -> &GameState {
        &self.state
    }
    pub fn pieces(&self) -> impl Iterator<Item = &PlacedPiece> {
        self.pieces.values()
    }
    pub fn to_player_view(&self, viewer: Player) -> PlayerView {
        PlayerView {
            version: 1,
            viewer,
            state: self.state.clone(),
            pieces: self
                .pieces
                .values()
                .map(|p| ViewPiece {
                    id: p.id,
                    owner: p.owner,
                    position: p.position,
                    piece: if p.owner == viewer {
                        MaskedPiece::Visible(p.piece)
                    } else {
                        MaskedPiece::Hidden
                    },
                })
                .collect(),
        }
    }
    pub fn move_piece(
        &mut self,
        player: Player,
        from: Position,
        to: Position,
    ) -> Result<Option<ChallengeResult>, GameError> {
        let (turn, grace) = match self.state {
            GameState::InProgress {
                turn,
                pending_draw,
                flag_grace,
            } if pending_draw.is_none() => (turn, flag_grace),
            GameState::InProgress { .. } => return Err(GameError::InvalidState),
            _ => return Err(GameError::InvalidState),
        };
        if turn != player {
            return Err(GameError::NotYourTurn);
        }
        if to.row >= ROWS || to.col >= COLS {
            return Err(GameError::OutOfBounds);
        }
        if from.row.abs_diff(to.row) + from.col.abs_diff(to.col) != 1 {
            return Err(GameError::IllegalMove);
        }
        let id = self
            .pieces
            .values()
            .find(|p| p.position == from)
            .map(|p| p.id)
            .ok_or(GameError::EmptySource)?;
        let moving = self
            .pieces
            .get(&id)
            .cloned()
            .ok_or(GameError::EmptySource)?;
        if moving.owner != player {
            return Err(GameError::NotYourTurn);
        }
        let target = self.pieces.values().find(|p| p.position == to).cloned();
        if target.as_ref().is_some_and(|p| p.owner == player) {
            return Err(GameError::FriendlyOccupied);
        }
        self.pieces
            .get_mut(&id)
            .ok_or(GameError::EmptySource)?
            .position = to;
        let mut result = None;
        if let Some(defender) = target {
            let outcome = resolve_challenge(moving.piece, defender.piece);
            result = Some(outcome);
            match outcome {
                ChallengeResult::AttackerWins => {
                    self.pieces.remove(&defender.id);
                    if defender.piece == Piece::Flag {
                        self.state =
                            GameState::Finished(GameOverReason::FlagCaptured { winner: player });
                        return Ok(result);
                    }
                }
                ChallengeResult::DefenderWins => {
                    self.pieces.remove(&id);
                    if moving.piece == Piece::Flag {
                        self.state = GameState::Finished(GameOverReason::FlagCaptured {
                            winner: player.opponent(),
                        });
                        return Ok(result);
                    }
                }
                ChallengeResult::BothEliminated => {
                    self.pieces.remove(&id);
                    self.pieces.remove(&defender.id);
                    if moving.piece == Piece::Flag || defender.piece == Piece::Flag {
                        let winner = if moving.piece == Piece::Flag {
                            player.opponent()
                        } else {
                            player
                        };
                        self.state = GameState::Finished(GameOverReason::FlagCaptured { winner });
                        return Ok(result);
                    }
                }
            }
        }
        if moving.piece == Piece::Flag && to.row == player.goal() {
            let adjacent_enemy = self.pieces.values().any(|p| {
                p.owner == player.opponent()
                    && p.position.row.abs_diff(to.row) + p.position.col.abs_diff(to.col) == 1
            });
            if !adjacent_enemy {
                self.state = GameState::Finished(GameOverReason::FlagReachedEnd { winner: player });
                return Ok(result);
            }
        }
        let next = player.opponent();
        let mut new_grace = grace;
        if let Some(owner) = grace {
            if player == owner.opponent() {
                self.state = GameState::Finished(GameOverReason::FlagReachedEnd { winner: owner });
                return Ok(result);
            }
        }
        if moving.piece == Piece::Flag && to.row == player.goal() {
            new_grace = Some(player)
        }
        self.state = GameState::InProgress {
            turn: next,
            pending_draw: None,
            flag_grace: new_grace,
        };
        Ok(result)
    }
    pub fn offer_draw(&mut self, player: Player) -> Result<(), GameError> {
        match &mut self.state {
            GameState::InProgress { pending_draw, .. } if pending_draw.is_none() => {
                *pending_draw = Some(player);
                Ok(())
            }
            _ => Err(GameError::InvalidState),
        }
    }
    pub fn respond_draw(&mut self, player: Player, accept: bool) -> Result<(), GameError> {
        match self.state {
            GameState::InProgress {
                pending_draw: Some(offerer),
                ..
            } if offerer != player => {
                if accept {
                    self.state = GameState::Finished(GameOverReason::Draw)
                } else if let GameState::InProgress {
                    turn,
                    pending_draw: _,
                    flag_grace,
                } = self.state.clone()
                {
                    self.state = GameState::InProgress {
                        turn,
                        pending_draw: None,
                        flag_grace,
                    }
                }
                Ok(())
            }
            _ => Err(GameError::InvalidDrawResponse),
        }
    }
}
fn roster() -> [(Piece, usize); 15] {
    use Piece::*;
    [
        (General5Star, 1),
        (General4Star, 1),
        (General3Star, 1),
        (General2Star, 1),
        (General1Star, 1),
        (Colonel, 1),
        (LtColonel, 1),
        (Major, 1),
        (Captain, 1),
        (FirstLieutenant, 1),
        (SecondLieutenant, 1),
        (Sergeant, 1),
        (Private, 6),
        (Spy, 2),
        (Flag, 1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combat_matrix_is_antisymmetric_except_flag_attack() {
        let kinds = [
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
            Piece::Spy,
            Piece::Flag,
        ];
        for a in kinds {
            for b in kinds {
                let r = resolve_challenge(a, b);
                let rev = resolve_challenge(b, a);
                let inverse = match r {
                    ChallengeResult::AttackerWins => ChallengeResult::DefenderWins,
                    ChallengeResult::DefenderWins => ChallengeResult::AttackerWins,
                    ChallengeResult::BothEliminated => ChallengeResult::BothEliminated,
                };
                if a == Piece::Flag && b == Piece::Flag {
                    assert_eq!(r, ChallengeResult::AttackerWins);
                } else {
                    assert_eq!(rev, inverse, "combat mismatch for {a:?} versus {b:?}");
                }
            }
        }
    }
    #[test]
    fn flag_attacks_flag_and_private_beats_spy() {
        assert_eq!(
            resolve_challenge(Piece::Flag, Piece::Flag),
            ChallengeResult::AttackerWins
        );
        assert_eq!(
            resolve_challenge(Piece::Private, Piece::Spy),
            ChallengeResult::AttackerWins
        );
    }
}
