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

/// The exact piece multiset each player deploys, in the order used by setup UIs.
pub const ROSTER: [Piece; 21] = [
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
#[derive(Clone, Debug, Eq, PartialEq)]
/// Arbiter-side piece data. Serialize `BoardState::to_player_view` for clients instead.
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
    Hidden { id: PieceId },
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
    pub state: ViewGameState,
    pub pieces: Vec<ViewPiece>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ViewGameState {
    Setup,
    InProgress {
        turn: Player,
        pending_draw: Option<Player>,
    },
    Finished(GameOverReason),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GameOverReason {
    FlagCaptured { winner: Player },
    FlagReachedEnd { winner: Player },
    Draw,
}
#[derive(Clone, Debug, Eq, PartialEq)]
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
        for player in [Player::White, Player::Black] {
            let army: Vec<_> = placements
                .iter()
                .filter(|p| p.owner == player)
                .map(|p| (p.piece, p.position))
                .collect();
            validate_deployment(player, &army)?;
        }
        let mut ids = BTreeMap::new();
        let mut squares = std::collections::BTreeSet::new();
        for p in placements {
            // Per-player validation above checked bounds, home zone, and within-army overlap.
            // This pass checks cross-player overlap and globally unique piece IDs.
            if !squares.insert(p.position) || ids.insert(p.id, p.clone()).is_some() {
                return Err(GameError::InvalidSetupPosition);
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
            state: match self.state {
                GameState::Setup => ViewGameState::Setup,
                GameState::InProgress {
                    turn, pending_draw, ..
                } => ViewGameState::InProgress { turn, pending_draw },
                GameState::Finished(reason) => ViewGameState::Finished(reason),
            },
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
                        MaskedPiece::Hidden { id: p.id }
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
        let flag_reached_goal = moving.piece == Piece::Flag && to.row == player.goal();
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
        let mut new_grace = grace;
        if flag_reached_goal && self.pieces.contains_key(&id) {
            let adjacent_enemy = self.pieces.values().any(|p| {
                p.owner == player.opponent()
                    && p.position.row.abs_diff(to.row) + p.position.col.abs_diff(to.col) == 1
            });
            if result.is_some() || !adjacent_enemy {
                self.state = GameState::Finished(GameOverReason::FlagReachedEnd { winner: player });
                return Ok(result);
            }
            new_grace = Some(player);
        }
        let next = player.opponent();
        if let Some(owner) = grace {
            if player == owner.opponent() {
                self.state = GameState::Finished(GameOverReason::FlagReachedEnd { winner: owner });
                return Ok(result);
            }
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

pub fn validate_deployment(player: Player, pieces: &[(Piece, Position)]) -> Result<(), GameError> {
    if pieces.len() != 21 {
        return Err(GameError::InvalidRoster);
    }
    let mut counts = BTreeMap::new();
    let mut squares = std::collections::BTreeSet::new();
    for (piece, position) in pieces {
        if position.row >= ROWS
            || position.col >= COLS
            || !player.home(position.row)
            || !squares.insert(*position)
        {
            return Err(GameError::InvalidSetupPosition);
        }
        *counts.entry(*piece).or_insert(0usize) += 1;
    }
    for (piece, expected) in roster() {
        if counts.get(&piece).copied().unwrap_or(0) != expected {
            return Err(GameError::InvalidRoster);
        }
    }
    Ok(())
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

    fn full_setup() -> Vec<PlacedPiece> {
        let mut pieces = Vec::new();
        for (side, owner) in [(0, Player::White), (1, Player::Black)] {
            for (index, piece) in ROSTER.iter().enumerate() {
                pieces.push(PlacedPiece {
                    id: PieceId((side * 21 + index) as u32),
                    owner,
                    piece: *piece,
                    position: Position {
                        row: (if side == 0 { 0 } else { 5 }) + ((index * 5 % 27) / 9) as u8,
                        col: ((index * 5) % 27 % 9) as u8,
                    },
                });
            }
        }
        pieces
    }

    fn position(row: u8, col: u8) -> Position {
        Position { row, col }
    }

    fn partial_board(pieces: &[(u32, Player, Piece, u8, u8)], turn: Player) -> BoardState {
        BoardState {
            pieces: pieces
                .iter()
                .map(|(id, owner, piece, row, col)| {
                    let placed = PlacedPiece {
                        id: PieceId(*id),
                        owner: *owner,
                        piece: *piece,
                        position: position(*row, *col),
                    };
                    (placed.id, placed)
                })
                .collect(),
            state: GameState::InProgress {
                turn,
                pending_draw: None,
                flag_grace: None,
            },
        }
    }

    #[test]
    fn every_combat_pair_matches_the_rules() {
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
                let expected = match (a, b) {
                    (Piece::Flag, Piece::Flag) => ChallengeResult::AttackerWins,
                    (Piece::Flag, _) => ChallengeResult::DefenderWins,
                    (_, Piece::Flag) => ChallengeResult::AttackerWins,
                    (Piece::Spy, Piece::Spy) => ChallengeResult::BothEliminated,
                    (Piece::Spy, Piece::Private) => ChallengeResult::DefenderWins,
                    (Piece::Private, Piece::Spy) => ChallengeResult::AttackerWins,
                    (Piece::Spy, _) => ChallengeResult::AttackerWins,
                    (_, Piece::Spy) => ChallengeResult::DefenderWins,
                    _ if a == b => ChallengeResult::BothEliminated,
                    _ if a.order() > b.order() => ChallengeResult::AttackerWins,
                    _ => ChallengeResult::DefenderWins,
                };
                assert_eq!(r, expected, "combat mismatch for {a:?} versus {b:?}");
            }
        }
    }

    #[test]
    fn setup_accepts_arbitrary_home_layout_and_rejects_invalid_rosters_or_squares() {
        let setup = full_setup();
        assert!(BoardState::setup(setup.clone(), Player::Black).is_ok());

        let mut missing_piece = setup.clone();
        missing_piece.pop();
        assert_eq!(
            BoardState::setup(missing_piece, Player::White),
            Err(GameError::InvalidRoster)
        );

        let mut duplicate_square = setup.clone();
        duplicate_square[1].position = duplicate_square[0].position;
        assert_eq!(
            BoardState::setup(duplicate_square, Player::White),
            Err(GameError::InvalidSetupPosition)
        );

        let mut cross_player_overlap = full_setup();
        cross_player_overlap[21].position = cross_player_overlap[0].position;
        assert_eq!(
            BoardState::setup(cross_player_overlap, Player::White),
            Err(GameError::InvalidSetupPosition)
        );

        let mut duplicate_id = setup.clone();
        duplicate_id[1].id = duplicate_id[0].id;
        assert_eq!(
            BoardState::setup(duplicate_id, Player::White),
            Err(GameError::InvalidSetupPosition)
        );

        let mut wrong_zone = setup;
        wrong_zone[0].position = position(3, 0);
        assert_eq!(
            BoardState::setup(wrong_zone, Player::White),
            Err(GameError::InvalidSetupPosition)
        );
    }

    #[test]
    fn movement_checks_bounds_orthogonality_ownership_friendly_blocking_and_turns() {
        let mut board = partial_board(
            &[
                (1, Player::White, Piece::Private, 0, 0),
                (2, Player::White, Piece::Spy, 0, 1),
                (3, Player::Black, Piece::Private, 7, 8),
            ],
            Player::White,
        );
        assert_eq!(
            board.move_piece(Player::White, position(0, 0), position(0, 1)),
            Err(GameError::FriendlyOccupied)
        );
        assert_eq!(
            board.move_piece(Player::White, position(0, 0), position(2, 0)),
            Err(GameError::IllegalMove)
        );
        assert_eq!(
            board.move_piece(Player::White, position(0, 0), position(0, 9)),
            Err(GameError::OutOfBounds)
        );
        assert_eq!(
            board.move_piece(Player::Black, position(7, 8), position(7, 7)),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(
            board.move_piece(Player::White, position(0, 0), position(1, 0)),
            Ok(None)
        );
        assert!(matches!(
            board.state(),
            GameState::InProgress {
                turn: Player::Black,
                ..
            }
        ));
    }

    #[test]
    fn challenge_applies_eliminations_and_flag_capture_ends_the_game() {
        let mut attacker_wins = partial_board(
            &[
                (1, Player::White, Piece::General5Star, 2, 0),
                (2, Player::Black, Piece::Private, 2, 1),
            ],
            Player::White,
        );
        assert_eq!(
            attacker_wins.move_piece(Player::White, position(2, 0), position(2, 1)),
            Ok(Some(ChallengeResult::AttackerWins))
        );
        assert_eq!(attacker_wins.pieces().count(), 1);

        let mut split = partial_board(
            &[
                (1, Player::White, Piece::Spy, 2, 0),
                (2, Player::Black, Piece::Spy, 2, 1),
            ],
            Player::White,
        );
        assert_eq!(
            split.move_piece(Player::White, position(2, 0), position(2, 1)),
            Ok(Some(ChallengeResult::BothEliminated))
        );
        assert_eq!(split.pieces().count(), 0);

        let mut flag_captured = partial_board(
            &[
                (1, Player::White, Piece::General5Star, 2, 0),
                (2, Player::Black, Piece::Flag, 2, 1),
            ],
            Player::White,
        );
        assert_eq!(
            flag_captured.move_piece(Player::White, position(2, 0), position(2, 1)),
            Ok(Some(ChallengeResult::AttackerWins))
        );
        assert_eq!(
            flag_captured.state(),
            &GameState::Finished(GameOverReason::FlagCaptured {
                winner: Player::White
            })
        );
    }

    #[test]
    fn flag_back_rank_wins_immediately_or_survives_one_opposing_turn() {
        let mut clear_run = partial_board(
            &[
                (1, Player::White, Piece::Flag, 6, 0),
                (2, Player::Black, Piece::Private, 7, 8),
            ],
            Player::White,
        );
        assert_eq!(
            clear_run.move_piece(Player::White, position(6, 0), position(7, 0)),
            Ok(None)
        );
        assert_eq!(
            clear_run.state(),
            &GameState::Finished(GameOverReason::FlagReachedEnd {
                winner: Player::White
            })
        );

        let mut grace = partial_board(
            &[
                (1, Player::White, Piece::Flag, 6, 0),
                (2, Player::Black, Piece::Private, 7, 1),
            ],
            Player::White,
        );
        assert_eq!(
            grace.move_piece(Player::White, position(6, 0), position(7, 0)),
            Ok(None)
        );
        assert!(matches!(
            grace.state(),
            GameState::InProgress {
                turn: Player::Black,
                flag_grace: Some(Player::White),
                ..
            }
        ));
        assert_eq!(
            grace.move_piece(Player::Black, position(7, 1), position(6, 1)),
            Ok(None)
        );
        assert_eq!(
            grace.state(),
            &GameState::Finished(GameOverReason::FlagReachedEnd {
                winner: Player::White
            })
        );

        let mut challenged = partial_board(
            &[
                (1, Player::White, Piece::Flag, 7, 0),
                (2, Player::Black, Piece::Private, 7, 1),
            ],
            Player::Black,
        );
        challenged.state = GameState::InProgress {
            turn: Player::Black,
            pending_draw: None,
            flag_grace: Some(Player::White),
        };
        assert_eq!(
            challenged.move_piece(Player::Black, position(7, 1), position(7, 0)),
            Ok(Some(ChallengeResult::AttackerWins))
        );
        assert_eq!(
            challenged.state(),
            &GameState::Finished(GameOverReason::FlagCaptured {
                winner: Player::Black
            })
        );
    }

    #[test]
    fn draw_requires_opponent_acceptance_and_rejection_preserves_turn() {
        let mut board = partial_board(&[], Player::Black);
        assert!(board.offer_draw(Player::White).is_ok());
        assert_eq!(
            board.move_piece(Player::Black, position(0, 0), position(0, 1)),
            Err(GameError::InvalidState)
        );
        assert_eq!(
            board.respond_draw(Player::White, true),
            Err(GameError::InvalidDrawResponse)
        );
        assert!(board.respond_draw(Player::White.opponent(), false).is_ok());
        assert!(matches!(
            board.state(),
            GameState::InProgress {
                turn: Player::Black,
                pending_draw: None,
                ..
            }
        ));
        assert!(board.offer_draw(Player::White).is_ok());
        assert!(board.respond_draw(Player::Black, true).is_ok());
        assert_eq!(board.state(), &GameState::Finished(GameOverReason::Draw));
    }

    #[test]
    fn player_view_does_not_reveal_pending_flag_grace() {
        let mut board = partial_board(&[(1, Player::White, Piece::Flag, 7, 0)], Player::Black);
        let without_grace = board.to_player_view(Player::Black);
        board.state = GameState::InProgress {
            turn: Player::Black,
            pending_draw: None,
            flag_grace: Some(Player::White),
        };
        let with_grace = board.to_player_view(Player::Black);
        assert_eq!(without_grace, with_grace);
    }
}
