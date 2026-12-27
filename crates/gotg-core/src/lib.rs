//! Rules engine and domain types for Game of the Generals.
//!
//! [`BoardState`] contains the complete arbiter-side position. Convert it with
//! [`BoardState::to_player_view`] before sending data to a player so opponent
//! ranks remain hidden.
//!
//! # Example
//!
//! ```
//! use gotg_core::{Player, Position, COLS, ROWS};
//! assert_eq!((ROWS, COLS), (8, 9));
//! assert_eq!(Player::White.opponent(), Player::Black);
//! assert!(Position::new(0, 0).is_some());
//! ```

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Number of board rows, numbered from White's home edge.
pub const ROWS: u8 = 8;
/// Number of board columns, numbered left to right from White's view.
pub const COLS: u8 = 9;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
/// Side to move or own pieces in a match.
pub enum Player {
    /// Home zone is rows 0 through 2.
    White,
    /// Home zone is rows 5 through 7.
    Black,
}
impl Player {
    /// Returns the opposing player.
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
/// Stable piece identifier within a match.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct PieceId(pub u32);
/// Board coordinate. Row 0 is White's home edge; column 0 is the left file.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct Position {
    /// Row in `0..ROWS`.
    pub row: u8,
    /// Column in `0..COLS`.
    pub col: u8,
}
impl Position {
    /// Constructs a coordinate if it lies within the board.
    pub fn new(row: u8, col: u8) -> Option<Self> {
        (row < ROWS && col < COLS).then_some(Self { row, col })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
/// Rank or special identity of a game piece.
pub enum Piece {
    /// Five-star general, the highest officer rank.
    General5Star,
    /// Four-star general.
    General4Star,
    /// Three-star general.
    General3Star,
    /// Two-star general.
    General2Star,
    /// One-star general.
    General1Star,
    /// Colonel.
    Colonel,
    /// Lieutenant colonel.
    LtColonel,
    /// Major.
    Major,
    /// Captain.
    Captain,
    /// First lieutenant.
    FirstLieutenant,
    /// Second lieutenant.
    SecondLieutenant,
    /// Sergeant.
    Sergeant,
    /// Private; six are included in each roster.
    Private,
    /// Spy; two are included in each roster.
    Spy,
    /// Flag; losing it ends the match.
    Flag,
}

/// Canonical 21-piece roster, including repeated pieces and setup order.
/// Each player must deploy exactly this multiset.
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
/// Public result of a resolved challenge.
pub enum ChallengeResult {
    /// The attacker defeats and removes the defender.
    AttackerWins,
    /// The defender defeats and removes the attacker.
    DefenderWins,
    /// Both pieces are removed.
    BothEliminated,
}
/// Resolves a challenge using the classic rank, Spy, Private, and Flag rules.
/// Game-ending consequences are applied by [`BoardState::apply_action`].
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
/// Complete arbiter-side piece data, including its true rank.
/// Do not send this type to players; use [`BoardState::to_player_view`].
pub struct PlacedPiece {
    /// Stable identity within the match.
    pub id: PieceId,
    /// Owner of the piece.
    pub owner: Player,
    /// True rank, available only to the arbiter-side engine.
    pub piece: Piece,
    /// Current board coordinate.
    pub position: Position,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "visibility", content = "piece", rename_all = "snake_case")]
/// Piece identity as revealed to one player.
pub enum MaskedPiece {
    /// Rank visible to the viewing player.
    Visible(Piece),
    /// Hidden opponent rank with an opaque ID for tracking.
    Hidden { id: PieceId },
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
/// One piece in a player-specific view.
pub struct ViewPiece {
    /// Stable opaque identity.
    pub id: PieceId,
    /// Owner of the piece.
    pub owner: Player,
    /// Current board coordinate.
    pub position: Position,
    /// Visible rank or hidden marker, depending on ownership.
    pub piece: MaskedPiece,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
/// One player's redacted snapshot of the board and public match state.
pub struct PlayerView {
    /// Data-shape version of this view.
    pub version: u16,
    /// Player for whom this view was generated.
    pub viewer: Player,
    /// Public lifecycle and turn state.
    pub state: ViewGameState,
    /// Board pieces with opponent ranks masked.
    pub pieces: Vec<ViewPiece>,
}

/// Public occupancy of a legal move destination.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum LegalMoveOccupancy {
    /// No piece occupies this destination.
    Empty,
    /// An opponent piece occupies this destination and may be challenged.
    Opponent,
}

/// A legal adjacent destination derived from a player's redacted view.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct LegalMoveDestination {
    /// Destination coordinate.
    pub position: Position,
    /// Public occupancy classification, without an opponent rank or identity.
    pub occupancy: LegalMoveOccupancy,
}

impl PlayerView {
    /// Returns legal destinations for one of the viewer's visible pieces.
    ///
    /// This view-based query requires the viewer to be the active player, no
    /// pending draw offer, and a visible owned source piece. It returns only
    /// in-bounds orthogonal neighbors that are not occupied by a friendly
    /// piece. Enemy destinations are classified by occupancy only; their ranks
    /// are never inspected or returned. The result is guidance, not authority:
    /// submit moves to [`BoardState::apply_action`] for definitive validation.
    pub fn legal_move_destinations(&self, from: Position) -> Vec<LegalMoveDestination> {
        if Position::new(from.row, from.col).is_none()
            || !matches!(
                self.state,
                ViewGameState::InProgress {
                    turn,
                    pending_draw: None
                } if turn == self.viewer
            )
            || !self.pieces.iter().any(|piece| {
                piece.position == from
                    && piece.owner == self.viewer
                    && matches!(piece.piece, MaskedPiece::Visible(_))
            })
        {
            return Vec::new();
        }

        let adjacent = [
            from.row
                .checked_sub(1)
                .and_then(|row| Position::new(row, from.col)),
            from.row
                .checked_add(1)
                .and_then(|row| Position::new(row, from.col)),
            from.col
                .checked_sub(1)
                .and_then(|col| Position::new(from.row, col)),
            from.col
                .checked_add(1)
                .and_then(|col| Position::new(from.row, col)),
        ];

        adjacent
            .into_iter()
            .flatten()
            .filter_map(|position| {
                if self
                    .pieces
                    .iter()
                    .any(|piece| piece.position == position && piece.owner == self.viewer)
                {
                    return None;
                }
                let occupancy = if self
                    .pieces
                    .iter()
                    .any(|piece| piece.position == position && piece.owner != self.viewer)
                {
                    LegalMoveOccupancy::Opponent
                } else {
                    LegalMoveOccupancy::Empty
                };
                Some(LegalMoveDestination {
                    position,
                    occupancy,
                })
            })
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
/// Public match lifecycle and turn state visible to a player.
pub enum ViewGameState {
    /// Deployment has not completed.
    Setup,
    InProgress {
        /// Player whose turn it is.
        turn: Player,
        /// Player with an unanswered draw offer, if any.
        pending_draw: Option<Player>,
    },
    /// Match has ended.
    Finished(GameOverReason),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
/// Public terminal result of a match.
pub enum GameOverReason {
    /// A challenge captured a player's Flag.
    FlagCaptured { winner: Player },
    /// A Flag reached the opponent's back rank and survived the grace rule.
    FlagReachedEnd { winner: Player },
    /// The opponent accepted a draw offer.
    Draw,
    /// A player resigned; the opponent is the winner.
    Resigned { player: Player },
}
/// An action submitted to the authoritative game state.
///
/// The player is explicit for every action so the engine can validate the
/// actor independently of the caller. This is a domain/history type, not a
/// network command; wire messages are defined by `gotg-protocol`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GameAction {
    /// Move one owned piece to an orthogonally adjacent square.
    Move {
        /// Player submitting the move.
        player: Player,
        /// Current square of the piece.
        from: Position,
        /// Adjacent destination square.
        to: Position,
    },
    /// Offer a draw to the opponent.
    OfferDraw {
        /// Player making the offer.
        player: Player,
    },
    /// Accept or reject the opponent's pending draw offer.
    RespondDraw {
        /// Player responding to the offer.
        player: Player,
        /// Whether to accept the draw.
        accept: bool,
    },
    /// Resign from an in-progress match.
    Resign {
        /// Player resigning.
        player: Player,
    },
}
/// Public effects of one accepted [`GameAction`].
///
/// This value contains only public challenge outcomes and opaque piece IDs;
/// it never contains piece ranks. Generate player-specific board snapshots
/// separately with [`BoardState::to_player_view`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct GameTransition {
    /// Action accepted by the engine.
    pub action: GameAction,
    /// Challenge result, if the action challenged an opposing piece.
    pub challenge: Option<ChallengeResult>,
    /// Opaque IDs removed from the board by this action.
    pub removed: Vec<PieceId>,
    /// Terminal result if this action ended the match.
    pub game_over: Option<GameOverReason>,
}
/// Complete engine state, including private Flag-grace tracking.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GameState {
    /// Setup has not completed.
    Setup,
    InProgress {
        /// Player who may make the next move.
        turn: Player,
        /// Player with a currently unanswered draw offer.
        pending_draw: Option<Player>,
        /// Owner of a Flag with its final challenge opportunity pending.
        flag_grace: Option<Player>,
    },
    /// Match has ended.
    Finished(GameOverReason),
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BoardState {
    pieces: BTreeMap<PieceId, PlacedPiece>,
    state: GameState,
}

/// Current version of the authoritative accepted-action record format.
pub const GAME_RECORD_FORMAT_VERSION: u16 = 1;
/// Current classic rules version understood by the engine.
pub const GAME_RULES_VERSION: u16 = 1;
/// Current JSON envelope version for a saved match archive.
pub const GAME_ARCHIVE_FORMAT_VERSION: u16 = 1;

/// Private authoritative match record suitable for replay and trusted storage.
///
/// Records include the complete initial deployments, including hidden ranks.
/// Do not send them to players or expose them as protocol events. Player
/// history must be produced as a separate redacted projection.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameRecord {
    format_version: u16,
    rules_version: u16,
    initial_pieces: Vec<PlacedPiece>,
    first_player: Player,
    actions: Vec<GameAction>,
}

impl GameRecord {
    /// Creates an empty record after validating the complete initial setup.
    pub fn new(initial_pieces: Vec<PlacedPiece>, first_player: Player) -> Result<Self, GameError> {
        BoardState::setup(initial_pieces.clone(), first_player)?;
        Ok(Self {
            format_version: GAME_RECORD_FORMAT_VERSION,
            rules_version: GAME_RULES_VERSION,
            initial_pieces,
            first_player,
            actions: Vec::new(),
        })
    }

    /// Returns the record format version.
    pub fn format_version(&self) -> u16 {
        self.format_version
    }

    /// Returns the game rules version used by this match.
    pub fn rules_version(&self) -> u16 {
        self.rules_version
    }

    /// Returns the complete private initial deployments.
    pub fn initial_pieces(&self) -> &[PlacedPiece] {
        &self.initial_pieces
    }

    /// Returns which player took the first turn.
    pub fn first_player(&self) -> Player {
        self.first_player
    }

    /// Returns accepted actions in order.
    pub fn actions(&self) -> &[GameAction] {
        &self.actions
    }
}

/// A versioned private JSON save containing the authoritative game record.
///
/// Archives include the complete initial deployments and therefore reveal
/// hidden ranks. Treat them as private game data; use [`GameRecord::public_history`]
/// when producing a player-facing history.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameArchive {
    format_version: u16,
    rules_version: u16,
    record: GameRecord,
}

/// Errors while reading or writing a versioned game archive.
#[derive(Debug, Error)]
pub enum ArchiveError {
    /// The JSON is malformed or does not match the archive schema.
    #[error("invalid game archive JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The archive envelope version is not supported by this engine.
    #[error("unsupported game archive format version {0}")]
    UnsupportedFormatVersion(u16),
    /// The rules version is not supported by this engine.
    #[error("unsupported game archive rules version {0}")]
    UnsupportedRulesVersion(u16),
}

/// Errors while validating a decoded archive and restoring a live recorder.
#[derive(Debug, Error)]
pub enum ArchiveRestoreError {
    /// The archive envelope is unsupported.
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    /// The envelope and its embedded record declare different rules versions.
    #[error(
        "archive rules version {archive_version} does not match record rules version {record_version}"
    )]
    RulesVersionMismatch {
        /// Rules version declared by the archive envelope.
        archive_version: u16,
        /// Rules version declared by the embedded record.
        record_version: u16,
    },
    /// The embedded setup or action log fails core validation.
    #[error(transparent)]
    InvalidRecord(#[from] ReplayError),
}

impl GameArchive {
    /// Wraps a private authoritative record in the current archive envelope.
    pub fn from_record(record: GameRecord) -> Self {
        Self {
            format_version: GAME_ARCHIVE_FORMAT_VERSION,
            rules_version: record.rules_version(),
            record,
        }
    }

    /// Returns the archive envelope version.
    pub fn format_version(&self) -> u16 {
        self.format_version
    }

    /// Returns the rules version declared by this archive.
    pub fn rules_version(&self) -> u16 {
        self.rules_version
    }

    /// Returns the private authoritative record contained in this archive.
    pub fn record(&self) -> &GameRecord {
        &self.record
    }

    /// Encodes this archive as compact JSON after checking supported versions.
    pub fn to_json(&self) -> Result<String, ArchiveError> {
        self.validate_versions()?;
        Ok(serde_json::to_string(self)?)
    }

    /// Decodes a JSON archive and rejects malformed data or unknown versions.
    pub fn from_json(json: &str) -> Result<Self, ArchiveError> {
        #[derive(Deserialize)]
        struct VersionHeader {
            format_version: u16,
            rules_version: u16,
        }

        // Read only the envelope versions before decoding the private record.
        let header: VersionHeader = serde_json::from_str(json)?;
        Self::validate_version_values(header.format_version, header.rules_version)?;
        let archive: Self = serde_json::from_str(json)?;
        archive.validate_versions()?;
        Ok(archive)
    }

    /// Validates the private record and restores its current board and log.
    ///
    /// The final board is derived only by validating the setup and replaying
    /// every action. No serialized `BoardState` or stored outcome is trusted.
    /// On any error, no partially restored recorder is returned.
    pub fn restore(self) -> Result<GameRecorder, ArchiveRestoreError> {
        self.validate_versions()?;
        if self.rules_version != self.record.rules_version() {
            return Err(ArchiveRestoreError::RulesVersionMismatch {
                archive_version: self.rules_version,
                record_version: self.record.rules_version(),
            });
        }
        let board = self.record.replay()?;
        Ok(GameRecorder {
            board,
            record: self.record,
        })
    }

    fn validate_versions(&self) -> Result<(), ArchiveError> {
        Self::validate_version_values(self.format_version, self.rules_version)
    }

    fn validate_version_values(
        format_version: u16,
        rules_version: u16,
    ) -> Result<(), ArchiveError> {
        if format_version != GAME_ARCHIVE_FORMAT_VERSION {
            return Err(ArchiveError::UnsupportedFormatVersion(format_version));
        }
        if rules_version != GAME_RULES_VERSION {
            return Err(ArchiveError::UnsupportedRulesVersion(rules_version));
        }
        Ok(())
    }
}

/// Live authoritative board paired with its accepted-action record.
///
/// Apply actions through this type when replay history must remain complete.
/// Rejected actions leave both the board and record unchanged.
#[derive(Debug)]
pub struct GameRecorder {
    board: BoardState,
    record: GameRecord,
}

impl GameRecorder {
    /// Creates a recorder after validating both complete deployments.
    pub fn new(initial_pieces: Vec<PlacedPiece>, first_player: Player) -> Result<Self, GameError> {
        let board = BoardState::setup(initial_pieces.clone(), first_player)?;
        let record = GameRecord {
            format_version: GAME_RECORD_FORMAT_VERSION,
            rules_version: GAME_RULES_VERSION,
            initial_pieces,
            first_player,
            actions: Vec::new(),
        };
        Ok(Self { board, record })
    }

    /// Applies an action and appends it only if the core accepts it.
    pub fn apply_action(&mut self, action: GameAction) -> Result<GameTransition, GameError> {
        let transition = self.board.apply_action(action)?;
        self.record.actions.push(transition.action.clone());
        Ok(transition)
    }

    /// Returns the current authoritative board.
    pub fn board(&self) -> &BoardState {
        &self.board
    }

    /// Returns the private record accumulated so far.
    pub fn record(&self) -> &GameRecord {
        &self.record
    }
}

/// Version of the redacted player-history projection.
pub const PUBLIC_GAME_HISTORY_VERSION: u16 = 1;

/// One rank-free accepted action in a player-specific history.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PublicGameEvent {
    /// Accepted action, with no piece identities or ranks.
    pub action: GameAction,
    /// Public challenge result, if this action challenged a piece.
    pub challenge: Option<ChallengeResult>,
    /// Opaque IDs removed by this action.
    pub removed: Vec<PieceId>,
    /// Public terminal result, if the action ended the game.
    pub game_over: Option<GameOverReason>,
    /// Player-specific board view after the action.
    pub view: PlayerView,
}

/// Redacted replay history intended for one player or a player-facing export.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PublicGameHistory {
    /// Projection data-shape version.
    pub version: u16,
    /// Player for whom all views in this history were generated.
    pub viewer: Player,
    /// Player-specific board view before the first action.
    pub initial_view: PlayerView,
    /// Accepted actions and their redacted resulting views, in order.
    pub events: Vec<PublicGameEvent>,
    /// Player-specific board view after the last action (or the initial view
    /// when there are no actions).
    pub final_view: PlayerView,
}

#[derive(Clone, Debug, Eq, PartialEq, Error)]
/// Failure returned when setup or a game action violates the rules.
pub enum GameError {
    /// Deployment does not contain the exact required piece multiset.
    #[error("setup must contain exactly the prescribed roster for both players")]
    InvalidRoster,
    /// A piece is out of bounds, outside its home zone, or shares a square/ID.
    #[error("piece is outside its owner's home zone or a square is occupied")]
    InvalidSetupPosition,
    /// The requested action is unavailable in the current lifecycle state.
    #[error("game is not accepting this action")]
    InvalidState,
    /// The moving piece does not belong to the active player.
    #[error("piece does not belong to the active player")]
    NotYourTurn,
    /// The destination is not exactly one orthogonal square from the source.
    #[error("destination must be one orthogonal square away")]
    IllegalMove,
    /// A friendly piece occupies the destination.
    #[error("destination is occupied by a friendly piece")]
    FriendlyOccupied,
    /// No piece occupies the source square.
    #[error("no piece exists at the source square")]
    EmptySource,
    /// No opponent offer is pending, or the offerer attempted to answer it.
    #[error("draw offer is absent or was made by the responding player")]
    InvalidDrawResponse,
    /// The destination coordinate lies outside the board.
    #[error("destination is outside the board")]
    OutOfBounds,
}

/// Failure encountered while validating or replaying an authoritative record.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum ReplayError {
    /// The record format is newer or otherwise unsupported by this engine.
    #[error("unsupported game record format version {0}")]
    UnsupportedFormatVersion(u16),
    /// The record uses rules this engine does not implement.
    #[error("unsupported game rules version {0}")]
    UnsupportedRulesVersion(u16),
    /// The initial deployment is not a valid complete match setup.
    #[error("invalid initial setup: {0}")]
    InvalidSetup(GameError),
    /// An accepted action at zero-based `index` is invalid during replay.
    #[error("recorded action {index} is invalid: {source}")]
    InvalidAction {
        /// Zero-based index in the action sequence.
        index: usize,
        /// Core validation error for this action.
        source: GameError,
    },
}

impl GameRecord {
    /// Replays the private record into a new authoritative board.
    ///
    /// This returns the complete arbiter-side state. Do not send it to a
    /// player; use [`Self::public_history`] for a redacted projection.
    pub fn replay(&self) -> Result<BoardState, ReplayError> {
        let mut board = self.initial_board()?;
        for (index, action) in self.actions.iter().enumerate() {
            board
                .apply_action(action.clone())
                .map_err(|source| ReplayError::InvalidAction { index, source })?;
        }
        Ok(board)
    }

    /// Replays the record and builds a history redacted for `viewer`.
    ///
    /// Opponent ranks remain hidden in the initial, intermediate, and final
    /// views. The returned history contains actions, public challenge results,
    /// and opaque removed IDs, never the authoritative setup or board.
    pub fn public_history(&self, viewer: Player) -> Result<PublicGameHistory, ReplayError> {
        let mut board = self.initial_board()?;
        let initial_view = board.to_player_view(viewer);
        let mut final_view = initial_view.clone();
        let mut events = Vec::with_capacity(self.actions.len());
        for (index, action) in self.actions.iter().enumerate() {
            let transition = board
                .apply_action(action.clone())
                .map_err(|source| ReplayError::InvalidAction { index, source })?;
            let view = board.to_player_view(viewer);
            events.push(PublicGameEvent {
                action: transition.action,
                challenge: transition.challenge,
                removed: transition.removed,
                game_over: transition.game_over,
                view: view.clone(),
            });
            final_view = view;
        }
        Ok(PublicGameHistory {
            version: PUBLIC_GAME_HISTORY_VERSION,
            viewer,
            initial_view,
            events,
            final_view,
        })
    }

    fn initial_board(&self) -> Result<BoardState, ReplayError> {
        if self.format_version != GAME_RECORD_FORMAT_VERSION {
            return Err(ReplayError::UnsupportedFormatVersion(self.format_version));
        }
        if self.rules_version != GAME_RULES_VERSION {
            return Err(ReplayError::UnsupportedRulesVersion(self.rules_version));
        }
        BoardState::setup(self.initial_pieces.clone(), self.first_player)
            .map_err(ReplayError::InvalidSetup)
    }
}

impl BoardState {
    /// Validates both full deployments and starts a match with `first` to move.
    ///
    /// Each side must deploy the exact [`ROSTER`] within its home zone. Squares
    /// and piece IDs must be globally unique. Invalid setup returns [`GameError`].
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
    /// Returns the current complete engine state.
    pub fn state(&self) -> &GameState {
        &self.state
    }
    /// Iterates over remaining pieces, including their true ranks.
    /// This is arbiter-side data and must not be exposed to a player.
    pub fn pieces(&self) -> impl Iterator<Item = &PlacedPiece> {
        self.pieces.values()
    }
    /// Builds a player-specific view that hides every opponent rank.
    /// Serialize this value for clients instead of the complete board.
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
    /// Applies one validated action and returns its public effects.
    ///
    /// Moves must be made by the active player. Draw responses must come from
    /// the recipient of the pending offer. Either player may resign at any
    /// point while the match is in progress, including while a draw offer is
    /// pending. Actions against a setup or finished state are rejected.
    pub fn apply_action(&mut self, action: GameAction) -> Result<GameTransition, GameError> {
        let (challenge, removed) = match &action {
            GameAction::Move { player, from, to } => self.apply_move(*player, *from, *to)?,
            GameAction::OfferDraw { player } => {
                self.apply_draw_offer(*player)?;
                (None, Vec::new())
            }
            GameAction::RespondDraw { player, accept } => {
                self.apply_draw_response(*player, *accept)?;
                (None, Vec::new())
            }
            GameAction::Resign { player } => {
                if !matches!(self.state, GameState::InProgress { .. }) {
                    return Err(GameError::InvalidState);
                }
                self.state = GameState::Finished(GameOverReason::Resigned { player: *player });
                (None, Vec::new())
            }
        };
        let game_over = match self.state {
            GameState::Finished(reason) => Some(reason),
            GameState::Setup | GameState::InProgress { .. } => None,
        };
        Ok(GameTransition {
            action,
            challenge,
            removed,
            game_over,
        })
    }

    /// Applies one orthogonal move, resolves challenges, and advances the state.
    ///
    /// Returns `Some(result)` when the destination held an opponent piece.
    /// Illegal actions return a [`GameError`]; successful Flag capture or
    /// back-rank arrival can finish the match immediately.
    pub fn move_piece(
        &mut self,
        player: Player,
        from: Position,
        to: Position,
    ) -> Result<Option<ChallengeResult>, GameError> {
        self.apply_action(GameAction::Move { player, from, to })
            .map(|transition| transition.challenge)
    }

    fn apply_move(
        &mut self,
        player: Player,
        from: Position,
        to: Position,
    ) -> Result<(Option<ChallengeResult>, Vec<PieceId>), GameError> {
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
        let mut removed = Vec::new();
        if let Some(defender) = target {
            let outcome = resolve_challenge(moving.piece, defender.piece);
            result = Some(outcome);
            match outcome {
                ChallengeResult::AttackerWins => {
                    self.pieces.remove(&defender.id);
                    removed.push(defender.id);
                    if defender.piece == Piece::Flag {
                        self.state =
                            GameState::Finished(GameOverReason::FlagCaptured { winner: player });
                        return Ok((result, removed));
                    }
                }
                ChallengeResult::DefenderWins => {
                    self.pieces.remove(&id);
                    removed.push(id);
                    if moving.piece == Piece::Flag {
                        self.state = GameState::Finished(GameOverReason::FlagCaptured {
                            winner: player.opponent(),
                        });
                        return Ok((result, removed));
                    }
                }
                ChallengeResult::BothEliminated => {
                    self.pieces.remove(&id);
                    self.pieces.remove(&defender.id);
                    removed.extend([id, defender.id]);
                    if moving.piece == Piece::Flag || defender.piece == Piece::Flag {
                        let winner = if moving.piece == Piece::Flag {
                            player.opponent()
                        } else {
                            player
                        };
                        self.state = GameState::Finished(GameOverReason::FlagCaptured { winner });
                        return Ok((result, removed));
                    }
                }
            }
        }
        // A pending Flag that survived this turn wins before the mover's own
        // back-rank arrival is considered.
        if let Some(owner) = grace {
            if player == owner.opponent() {
                self.state = GameState::Finished(GameOverReason::FlagReachedEnd { winner: owner });
                return Ok((result, removed));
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
                return Ok((result, removed));
            }
            new_grace = Some(player);
        }
        self.state = GameState::InProgress {
            turn: player.opponent(),
            pending_draw: None,
            flag_grace: new_grace,
        };
        Ok((result, removed))
    }
    /// Offers a draw. An offer alone does not end the match.
    pub fn offer_draw(&mut self, player: Player) -> Result<(), GameError> {
        self.apply_action(GameAction::OfferDraw { player })
            .map(|_| ())
    }

    fn apply_draw_offer(&mut self, player: Player) -> Result<(), GameError> {
        match &mut self.state {
            GameState::InProgress { pending_draw, .. } if pending_draw.is_none() => {
                *pending_draw = Some(player);
                Ok(())
            }
            _ => Err(GameError::InvalidState),
        }
    }
    /// Accepts or rejects the pending draw offer as the recipient.
    /// Acceptance ends the match; rejection clears the offer and restores the
    /// offerer's turn. The offerer cannot answer their own offer.
    pub fn respond_draw(&mut self, player: Player, accept: bool) -> Result<(), GameError> {
        self.apply_action(GameAction::RespondDraw { player, accept })
            .map(|_| ())
    }

    fn apply_draw_response(&mut self, player: Player, accept: bool) -> Result<(), GameError> {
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

/// Validates a deployment against the exact roster and a player's home zone.
///
/// Layout is otherwise unrestricted. Coordinates must be in bounds and unique.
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

    fn flag_grace_setup() -> Vec<PlacedPiece> {
        let white_positions: Vec<_> = (0..3)
            .flat_map(|row| (0..COLS).map(move |col| position(row, col)))
            .filter(|square| *square != position(2, 0))
            .take(20)
            .collect();
        let black_runner = position(6, 1);
        let black_blocker = position(5, 0);
        let black_adjacent = position(7, 1);
        let empty_squares = [
            position(5, 1),
            position(6, 0),
            position(7, 0),
            position(6, 2),
            position(6, 3),
            position(6, 4),
        ];
        let black_positions: Vec<_> = (5..8)
            .flat_map(|row| (0..COLS).map(move |col| position(row, col)))
            .filter(|square| {
                *square != black_runner
                    && *square != black_blocker
                    && *square != black_adjacent
                    && !empty_squares.contains(square)
            })
            .collect();
        assert_eq!(white_positions.len(), 20);
        assert_eq!(black_positions.len(), 18);

        let mut pieces = Vec::with_capacity(42);
        for (index, piece) in ROSTER.iter().enumerate() {
            pieces.push(PlacedPiece {
                id: PieceId(index as u32),
                owner: Player::White,
                piece: *piece,
                position: if *piece == Piece::Flag {
                    position(2, 0)
                } else {
                    white_positions[if index < 20 { index } else { index - 1 }]
                },
            });
        }
        pieces.extend(ROSTER.iter().enumerate().map(|(index, piece)| {
            let position = match index {
                0 => black_runner,
                1 => black_blocker,
                2 => black_adjacent,
                _ => black_positions[index - 3],
            };
            PlacedPiece {
                id: PieceId((index + 21) as u32),
                owner: Player::Black,
                piece: *piece,
                position,
            }
        }));
        pieces
    }

    fn position(row: u8, col: u8) -> Position {
        Position { row, col }
    }

    fn flag_grace_recorder() -> GameRecorder {
        let mut recorder =
            GameRecorder::new(flag_grace_setup(), Player::White).expect("valid flag-grace setup");
        for action in [
            GameAction::Move {
                player: Player::White,
                from: position(2, 0),
                to: position(3, 0),
            },
            GameAction::Move {
                player: Player::Black,
                from: position(6, 1),
                to: position(6, 2),
            },
            GameAction::Move {
                player: Player::White,
                from: position(3, 0),
                to: position(4, 0),
            },
            GameAction::Move {
                player: Player::Black,
                from: position(5, 0),
                to: position(5, 1),
            },
            GameAction::Move {
                player: Player::White,
                from: position(4, 0),
                to: position(5, 0),
            },
            GameAction::Move {
                player: Player::Black,
                from: position(6, 2),
                to: position(6, 3),
            },
            GameAction::Move {
                player: Player::White,
                from: position(5, 0),
                to: position(6, 0),
            },
            GameAction::Move {
                player: Player::Black,
                from: position(6, 3),
                to: position(6, 4),
            },
            GameAction::Move {
                player: Player::White,
                from: position(6, 0),
                to: position(7, 0),
            },
        ] {
            recorder
                .apply_action(action)
                .expect("flag-grace sequence action is legal");
        }
        recorder
    }

    fn flag_capture_recorder() -> GameRecorder {
        let mut setup = full_setup();
        let white_flag = setup
            .iter()
            .position(|piece| piece.owner == Player::White && piece.piece == Piece::Flag)
            .expect("white flag exists");
        let flag_start = setup[white_flag].position;
        let flag_destination = position(2, 0);
        let destination_occupant = setup
            .iter()
            .position(|piece| piece.position == flag_destination)
            .expect("flag home destination occupant exists");
        setup[white_flag].position = flag_destination;
        setup[destination_occupant].position = flag_start;

        let attacker = setup
            .iter()
            .position(|piece| piece.owner == Player::Black && piece.piece == Piece::Private)
            .expect("black private exists");
        let attacker_start = setup[attacker].position;
        let attacker_destination = position(5, 0);
        let attacker_destination_occupant = setup
            .iter()
            .position(|piece| piece.position == attacker_destination)
            .expect("black attacker destination occupant exists");
        setup[attacker].position = attacker_destination;
        setup[attacker_destination_occupant].position = attacker_start;
        let mut recorder =
            GameRecorder::new(setup, Player::White).expect("valid flag-capture setup");

        recorder
            .apply_action(GameAction::Move {
                player: Player::White,
                from: flag_destination,
                to: position(3, 0),
            })
            .expect("white flag moves toward the buffer");

        let filler_move = recorder
            .board()
            .pieces()
            .filter(|piece| {
                piece.owner == Player::Black
                    && piece.id != recorder.record().initial_pieces[attacker].id
            })
            .find_map(|piece| {
                [
                    Position::new(piece.position.row.saturating_sub(1), piece.position.col),
                    Position::new(piece.position.row + 1, piece.position.col),
                    Position::new(piece.position.row, piece.position.col.saturating_sub(1)),
                    Position::new(piece.position.row, piece.position.col + 1),
                ]
                .into_iter()
                .flatten()
                .find(|to| {
                    *to != position(5, 0)
                        && recorder.board().pieces().all(|other| other.position != *to)
                })
                .map(|to| (piece.position, to))
            })
            .expect("black has a non-blocking filler move");
        recorder
            .apply_action(GameAction::Move {
                player: Player::Black,
                from: filler_move.0,
                to: filler_move.1,
            })
            .expect("black filler move is legal");
        recorder
            .apply_action(GameAction::Move {
                player: Player::White,
                from: position(3, 0),
                to: position(4, 0),
            })
            .expect("white flag advances to the buffer");
        recorder
            .apply_action(GameAction::Move {
                player: Player::Black,
                from: position(5, 0),
                to: position(4, 0),
            })
            .expect("black private captures the white flag");
        recorder
    }

    fn first_legal_move(recorder: &GameRecorder, player: Player) -> GameAction {
        recorder
            .board()
            .pieces()
            .filter(|piece| piece.owner == player)
            .find_map(|piece| {
                [
                    piece
                        .position
                        .row
                        .checked_sub(1)
                        .map(|row| position(row, piece.position.col)),
                    piece
                        .position
                        .row
                        .checked_add(1)
                        .map(|row| position(row, piece.position.col)),
                    piece
                        .position
                        .col
                        .checked_sub(1)
                        .map(|col| position(piece.position.row, col)),
                    piece
                        .position
                        .col
                        .checked_add(1)
                        .map(|col| position(piece.position.row, col)),
                ]
                .into_iter()
                .flatten()
                .find(|destination| {
                    destination.row < ROWS
                        && destination.col < COLS
                        && recorder
                            .board()
                            .pieces()
                            .all(|other| other.position != *destination)
                })
                .map(|destination| GameAction::Move {
                    player,
                    from: piece.position,
                    to: destination,
                })
            })
            .expect("the selected player has an available adjacent square")
    }

    fn archive_round_trip(recorder: &GameRecorder) -> GameRecorder {
        let archive = GameArchive::from_record(recorder.record().clone());
        GameArchive::from_json(&archive.to_json().expect("encode archive"))
            .expect("decode archive")
            .restore()
            .expect("restore validated archive")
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
    fn apply_action_reports_public_challenge_effects_without_piece_ranks() {
        let mut board = partial_board(
            &[
                (1, Player::White, Piece::General5Star, 2, 0),
                (2, Player::Black, Piece::Flag, 2, 1),
            ],
            Player::White,
        );
        let transition = board
            .apply_action(GameAction::Move {
                player: Player::White,
                from: position(2, 0),
                to: position(2, 1),
            })
            .expect("valid challenge");

        assert_eq!(
            transition.action,
            GameAction::Move {
                player: Player::White,
                from: position(2, 0),
                to: position(2, 1),
            }
        );
        assert_eq!(transition.challenge, Some(ChallengeResult::AttackerWins));
        assert_eq!(transition.removed, vec![PieceId(2)]);
        assert_eq!(
            transition.game_over,
            Some(GameOverReason::FlagCaptured {
                winner: Player::White
            })
        );
    }

    #[test]
    fn resignation_is_available_to_either_player_and_ends_pending_draw() {
        for (offerer, resigning) in [
            (Player::White, Player::White),
            (Player::White, Player::Black),
        ] {
            let mut board = partial_board(
                &[
                    (1, Player::White, Piece::General5Star, 0, 0),
                    (2, Player::Black, Piece::Flag, 7, 8),
                ],
                Player::Black,
            );
            board.offer_draw(offerer).expect("draw offer");
            let transition = board
                .apply_action(GameAction::Resign { player: resigning })
                .expect("either player can resign");
            let expected = GameOverReason::Resigned { player: resigning };
            assert_eq!(transition.game_over, Some(expected));
            assert_eq!(board.state(), &GameState::Finished(expected));
            for viewer in [Player::White, Player::Black] {
                let view = board.to_player_view(viewer);
                assert_eq!(view.state, ViewGameState::Finished(expected));
                assert!(view
                    .pieces
                    .iter()
                    .filter(|piece| piece.owner != viewer)
                    .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
            }
            assert_eq!(
                board.move_piece(Player::Black, position(7, 8), position(7, 7)),
                Err(GameError::InvalidState)
            );
            assert_eq!(
                board.apply_action(GameAction::Resign { player: resigning }),
                Err(GameError::InvalidState)
            );
            assert_eq!(
                board.respond_draw(resigning.opponent(), true),
                Err(GameError::InvalidDrawResponse)
            );
        }
    }

    #[test]
    fn resignation_is_rejected_before_match_start() {
        let mut board = partial_board(&[], Player::White);
        board.state = GameState::Setup;
        assert_eq!(
            board.apply_action(GameAction::Resign {
                player: Player::White
            }),
            Err(GameError::InvalidState)
        );
    }

    #[test]
    fn recorder_appends_only_actions_accepted_by_the_core() {
        let mut recorder =
            GameRecorder::new(full_setup(), Player::White).expect("valid setup starts a recorder");
        assert_eq!(
            recorder.record().format_version(),
            GAME_RECORD_FORMAT_VERSION
        );
        assert_eq!(recorder.record().rules_version(), GAME_RULES_VERSION);
        assert_eq!(recorder.record().first_player(), Player::White);
        assert_eq!(recorder.record().initial_pieces().len(), 42);
        assert!(recorder.record().actions().is_empty());

        let (from, to) = recorder
            .board()
            .pieces()
            .filter(|piece| piece.owner == Player::White)
            .find_map(|piece| {
                [
                    Position::new(piece.position.row.saturating_sub(1), piece.position.col),
                    Position::new(piece.position.row + 1, piece.position.col),
                    Position::new(piece.position.row, piece.position.col.saturating_sub(1)),
                    Position::new(piece.position.row, piece.position.col + 1),
                ]
                .into_iter()
                .flatten()
                .find(|destination| {
                    !recorder
                        .board()
                        .pieces()
                        .any(|other| other.position == *destination)
                })
                .map(|destination| (piece.position, destination))
            })
            .expect("starting army has an available adjacent square");
        let action = GameAction::Move {
            player: Player::White,
            from,
            to,
        };
        let transition = recorder
            .apply_action(action.clone())
            .expect("valid action is accepted");
        assert_eq!(transition.action, action);
        assert_eq!(recorder.record().actions(), &[action]);

        let board_before_rejection = recorder.board().clone();
        assert_eq!(
            recorder.apply_action(GameAction::Move {
                player: Player::White,
                from,
                to,
            }),
            Err(GameError::NotYourTurn)
        );
        assert_eq!(recorder.board(), &board_before_rejection);
        assert_eq!(recorder.record().actions().len(), 1);
    }

    #[test]
    fn replay_reaches_the_recorded_state_for_moves_draws_and_resignation() {
        let mut recorder =
            GameRecorder::new(full_setup(), Player::White).expect("valid setup starts a recorder");
        let (from, to) = recorder
            .board()
            .pieces()
            .filter(|piece| piece.owner == Player::White)
            .find_map(|piece| {
                [
                    Position::new(piece.position.row.saturating_sub(1), piece.position.col),
                    Position::new(piece.position.row + 1, piece.position.col),
                    Position::new(piece.position.row, piece.position.col.saturating_sub(1)),
                    Position::new(piece.position.row, piece.position.col + 1),
                ]
                .into_iter()
                .flatten()
                .find(|destination| {
                    !recorder
                        .board()
                        .pieces()
                        .any(|other| other.position == *destination)
                })
                .map(|destination| (piece.position, destination))
            })
            .expect("starting army has an available adjacent square");
        recorder
            .apply_action(GameAction::Move {
                player: Player::White,
                from,
                to,
            })
            .expect("move is legal");
        recorder
            .apply_action(GameAction::OfferDraw {
                player: Player::Black,
            })
            .expect("draw offer is legal");
        recorder
            .apply_action(GameAction::RespondDraw {
                player: Player::White,
                accept: false,
            })
            .expect("draw rejection is legal");
        recorder
            .apply_action(GameAction::OfferDraw {
                player: Player::Black,
            })
            .expect("second draw offer is legal");
        recorder
            .apply_action(GameAction::RespondDraw {
                player: Player::White,
                accept: true,
            })
            .expect("draw acceptance is legal");
        assert_eq!(
            recorder.board().state(),
            &GameState::Finished(GameOverReason::Draw)
        );
        assert_eq!(recorder.record().replay(), Ok(recorder.board().clone()));

        let mut resigned =
            GameRecorder::new(full_setup(), Player::White).expect("valid setup starts a recorder");
        resigned
            .apply_action(GameAction::Resign {
                player: Player::Black,
            })
            .expect("resignation is legal");
        assert_eq!(resigned.record().replay(), Ok(resigned.board().clone()));

        let mut action_after_end = resigned.record().clone();
        action_after_end.actions.push(GameAction::Resign {
            player: Player::White,
        });
        assert_eq!(
            action_after_end.replay(),
            Err(ReplayError::InvalidAction {
                index: 1,
                source: GameError::InvalidState,
            })
        );
    }

    #[test]
    fn replay_preserves_pending_flag_grace_and_reports_bad_action_index() {
        let recorder = flag_grace_recorder();
        assert!(matches!(
            recorder.board().state(),
            GameState::InProgress {
                turn: Player::Black,
                flag_grace: Some(Player::White),
                ..
            }
        ));
        assert_eq!(recorder.record().replay(), Ok(recorder.board().clone()));

        let mut invalid = recorder.record().clone();
        invalid.actions.push(GameAction::Move {
            player: Player::White,
            from: position(0, 0),
            to: position(0, 2),
        });
        assert_eq!(
            invalid.replay(),
            Err(ReplayError::InvalidAction {
                index: 9,
                source: GameError::NotYourTurn,
            })
        );
    }

    #[test]
    fn replay_rejects_unsupported_versions_and_invalid_initial_setup() {
        let mut record = GameRecord::new(full_setup(), Player::White).expect("valid setup");
        record.format_version += 1;
        assert_eq!(
            record.replay(),
            Err(ReplayError::UnsupportedFormatVersion(
                GAME_RECORD_FORMAT_VERSION + 1
            ))
        );

        let mut record = GameRecord::new(full_setup(), Player::White).expect("valid setup");
        record.rules_version += 1;
        assert_eq!(
            record.replay(),
            Err(ReplayError::UnsupportedRulesVersion(GAME_RULES_VERSION + 1))
        );

        let mut record = GameRecord::new(full_setup(), Player::White).expect("valid setup");
        record.initial_pieces.pop();
        assert_eq!(
            record.replay(),
            Err(ReplayError::InvalidSetup(GameError::InvalidRoster))
        );
    }

    #[test]
    fn game_archive_round_trips_and_rejects_unknown_versions_or_malformed_json() {
        let record = GameRecord::new(full_setup(), Player::Black).expect("valid setup");
        let archive = GameArchive::from_record(record);
        let json = archive.to_json().expect("encode archive");
        let decoded = GameArchive::from_json(&json).expect("decode archive");
        assert_eq!(decoded, archive);
        assert_eq!(decoded.format_version(), GAME_ARCHIVE_FORMAT_VERSION);
        assert_eq!(decoded.rules_version(), GAME_RULES_VERSION);

        let mut unsupported_format: serde_json::Value =
            serde_json::from_str(&json).expect("archive JSON value");
        unsupported_format["format_version"] = serde_json::json!(GAME_ARCHIVE_FORMAT_VERSION + 1);
        unsupported_format["record"] =
            serde_json::json!("malformed payload ignored until version check");
        assert!(matches!(
            GameArchive::from_json(&unsupported_format.to_string()),
            Err(ArchiveError::UnsupportedFormatVersion(version))
                if version == GAME_ARCHIVE_FORMAT_VERSION + 1
        ));

        let mut unsupported_rules: serde_json::Value =
            serde_json::from_str(&json).expect("archive JSON value");
        unsupported_rules["rules_version"] = serde_json::json!(GAME_RULES_VERSION + 1);
        assert!(matches!(
            GameArchive::from_json(&unsupported_rules.to_string()),
            Err(ArchiveError::UnsupportedRulesVersion(version))
                if version == GAME_RULES_VERSION + 1
        ));

        assert!(matches!(
            GameArchive::from_json("{ malformed"),
            Err(ArchiveError::Json(_))
        ));
        assert!(matches!(
            GameArchive::from_json("{\"format_version\":1}"),
            Err(ArchiveError::Json(_))
        ));

        let mut unknown_field: serde_json::Value =
            serde_json::from_str(&json).expect("archive JSON value");
        unknown_field["unexpected"] = serde_json::json!(true);
        assert!(matches!(
            GameArchive::from_json(&unknown_field.to_string()),
            Err(ArchiveError::Json(_))
        ));
    }

    #[test]
    fn archives_restore_active_pending_grace_and_all_terminal_states() {
        let mut active =
            GameRecorder::new(full_setup(), Player::White).expect("valid active setup");
        let first_action = first_legal_move(&active, Player::White);
        active
            .apply_action(first_action)
            .expect("first move is legal");
        let mut restored_active = archive_round_trip(&active);
        let next_action = first_legal_move(&active, Player::Black);
        for action in [
            next_action,
            GameAction::OfferDraw {
                player: Player::White,
            },
            GameAction::RespondDraw {
                player: Player::Black,
                accept: false,
            },
            GameAction::OfferDraw {
                player: Player::White,
            },
            GameAction::RespondDraw {
                player: Player::Black,
                accept: true,
            },
        ] {
            assert_eq!(
                active.apply_action(action.clone()),
                restored_active.apply_action(action)
            );
            assert_eq!(active.board(), restored_active.board());
            assert_eq!(active.record(), restored_active.record());
            for viewer in [Player::White, Player::Black] {
                assert_eq!(
                    active.board().to_player_view(viewer),
                    restored_active.board().to_player_view(viewer)
                );
            }
        }

        let mut pending_draw =
            GameRecorder::new(full_setup(), Player::White).expect("valid draw setup");
        pending_draw
            .apply_action(GameAction::OfferDraw {
                player: Player::White,
            })
            .expect("offer draw");
        assert_eq!(
            archive_round_trip(&pending_draw).board(),
            pending_draw.board()
        );

        let flag_grace = flag_grace_recorder();
        assert!(matches!(
            flag_grace.board().state(),
            GameState::InProgress {
                turn: Player::Black,
                flag_grace: Some(Player::White),
                ..
            }
        ));
        assert_eq!(archive_round_trip(&flag_grace).board(), flag_grace.board());

        let mut flag_reached = flag_grace_recorder();
        flag_reached
            .apply_action(GameAction::Move {
                player: Player::Black,
                from: position(7, 1),
                to: position(6, 1),
            })
            .expect("black uses its final turn without challenging");
        assert_eq!(
            flag_reached.board().state(),
            &GameState::Finished(GameOverReason::FlagReachedEnd {
                winner: Player::White
            })
        );
        assert_eq!(
            archive_round_trip(&flag_reached).board(),
            flag_reached.board()
        );

        let flag_captured = flag_capture_recorder();
        assert_eq!(
            flag_captured.board().state(),
            &GameState::Finished(GameOverReason::FlagCaptured {
                winner: Player::Black
            })
        );
        assert_eq!(
            archive_round_trip(&flag_captured).board(),
            flag_captured.board()
        );

        let mut draw = GameRecorder::new(full_setup(), Player::White).expect("valid draw setup");
        draw.apply_action(GameAction::OfferDraw {
            player: Player::White,
        })
        .expect("offer draw");
        draw.apply_action(GameAction::RespondDraw {
            player: Player::Black,
            accept: true,
        })
        .expect("accept draw");
        assert_eq!(
            draw.board().state(),
            &GameState::Finished(GameOverReason::Draw)
        );
        assert_eq!(archive_round_trip(&draw).board(), draw.board());

        let mut resigned =
            GameRecorder::new(full_setup(), Player::White).expect("valid resignation setup");
        resigned
            .apply_action(GameAction::Resign {
                player: Player::Black,
            })
            .expect("resignation");
        assert_eq!(
            resigned.board().state(),
            &GameState::Finished(GameOverReason::Resigned {
                player: Player::Black
            })
        );
        assert_eq!(archive_round_trip(&resigned).board(), resigned.board());
    }

    #[test]
    fn archive_restore_rejects_invalid_setup_actions_and_version_mismatch() {
        let valid = GameRecord::new(full_setup(), Player::White).expect("valid record");

        let mut invalid_coordinate = GameArchive::from_record(valid.clone());
        invalid_coordinate.record.initial_pieces[0].position.row = ROWS;
        assert!(matches!(
            archive_round_trip_error(invalid_coordinate),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidSetup(
                GameError::InvalidSetupPosition
            ))
        ));

        let mut duplicate_id = GameArchive::from_record(valid.clone());
        duplicate_id.record.initial_pieces[1].id = duplicate_id.record.initial_pieces[0].id;
        assert!(matches!(
            archive_round_trip_error(duplicate_id),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidSetup(
                GameError::InvalidSetupPosition
            ))
        ));

        let mut duplicate_square = GameArchive::from_record(valid.clone());
        duplicate_square.record.initial_pieces[1].position =
            duplicate_square.record.initial_pieces[0].position;
        assert!(matches!(
            archive_round_trip_error(duplicate_square),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidSetup(
                GameError::InvalidSetupPosition
            ))
        ));

        let mut invalid_roster = GameArchive::from_record(valid.clone());
        invalid_roster.record.initial_pieces.pop();
        assert!(matches!(
            archive_round_trip_error(invalid_roster),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidSetup(GameError::InvalidRoster))
        ));

        let mut illegal_action = GameArchive::from_record(valid.clone());
        illegal_action.record.actions.push(GameAction::Move {
            player: Player::White,
            from: position(0, 0),
            to: position(0, 2),
        });
        assert!(matches!(
            archive_round_trip_error(illegal_action),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidAction {
                index: 0,
                source: GameError::IllegalMove,
            })
        ));

        let mut out_of_bounds_action = GameArchive::from_record(valid.clone());
        out_of_bounds_action.record.actions.push(GameAction::Move {
            player: Player::White,
            from: position(0, 0),
            to: position(0, COLS),
        });
        assert!(matches!(
            archive_round_trip_error(out_of_bounds_action),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidAction {
                index: 0,
                source: GameError::OutOfBounds,
            })
        ));

        let mut unsupported_record_version = GameArchive::from_record(valid.clone());
        unsupported_record_version.record.format_version += 1;
        assert!(matches!(
            archive_round_trip_error(unsupported_record_version),
            ArchiveRestoreError::InvalidRecord(ReplayError::UnsupportedFormatVersion(version))
                if version == GAME_RECORD_FORMAT_VERSION + 1
        ));

        let mut mismatch = GameArchive::from_record(valid);
        mismatch.record.rules_version += 1;
        assert!(matches!(
            archive_round_trip_error(mismatch),
            ArchiveRestoreError::RulesVersionMismatch {
                archive_version: GAME_RULES_VERSION,
                record_version,
            } if record_version == GAME_RULES_VERSION + 1
        ));

        let mut after_terminal =
            GameRecorder::new(full_setup(), Player::White).expect("valid terminal setup");
        after_terminal
            .apply_action(GameAction::Resign {
                player: Player::Black,
            })
            .expect("resignation");
        let mut invalid_terminal = GameArchive::from_record(after_terminal.record().clone());
        invalid_terminal.record.actions.push(GameAction::Resign {
            player: Player::White,
        });
        assert!(matches!(
            archive_round_trip_error(invalid_terminal),
            ArchiveRestoreError::InvalidRecord(ReplayError::InvalidAction {
                index: 1,
                source: GameError::InvalidState,
            })
        ));
    }

    fn archive_round_trip_error(archive: GameArchive) -> ArchiveRestoreError {
        let json = archive.to_json().expect("encode archive fixture");
        GameArchive::from_json(&json)
            .expect("decode archive fixture")
            .restore()
            .expect_err("invalid archive must be rejected")
    }

    #[test]
    fn public_history_keeps_opponent_ranks_hidden_in_views_and_json() {
        let mut recorder =
            GameRecorder::new(full_setup(), Player::White).expect("valid setup starts a recorder");
        recorder
            .apply_action(GameAction::Resign {
                player: Player::Black,
            })
            .expect("resignation is legal");
        let history = recorder
            .record()
            .public_history(Player::White)
            .expect("build player history");
        assert_eq!(history.version, PUBLIC_GAME_HISTORY_VERSION);
        assert_eq!(history.events.len(), 1);
        assert_eq!(
            history.events[0].action,
            GameAction::Resign {
                player: Player::Black
            }
        );

        let history_json = serde_json::to_value(&history).expect("serialize player history");
        for view in std::iter::once(&history_json["initial_view"])
            .chain(
                history_json["events"]
                    .as_array()
                    .expect("events array")
                    .iter()
                    .map(|event| &event["view"]),
            )
            .chain(std::iter::once(&history_json["final_view"]))
        {
            for piece in view["pieces"].as_array().expect("view pieces") {
                if piece["owner"] == "Black" {
                    assert_eq!(piece["piece"]["visibility"], "hidden");
                    assert!(piece["piece"]["piece"].get("rank").is_none());
                }
            }
        }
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
    fn pending_flag_grace_wins_over_a_rival_flag_reaching_the_back_rank() {
        // Black's Flag runs to an unguarded and then to a guarded square.
        for white_guard in [(0, 8), (0, 1)] {
            let mut board = partial_board(
                &[
                    (1, Player::White, Piece::Flag, 6, 0),
                    (2, Player::Black, Piece::Private, 7, 1),
                    (3, Player::Black, Piece::Flag, 1, 0),
                    (
                        4,
                        Player::White,
                        Piece::Private,
                        white_guard.0,
                        white_guard.1,
                    ),
                ],
                Player::White,
            );
            assert_eq!(
                board.move_piece(Player::White, position(6, 0), position(7, 0)),
                Ok(None)
            );
            assert_eq!(
                board.move_piece(Player::Black, position(1, 0), position(0, 0)),
                Ok(None)
            );
            assert_eq!(
                board.state(),
                &GameState::Finished(GameOverReason::FlagReachedEnd {
                    winner: Player::White
                })
            );
        }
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

    #[test]
    fn player_view_legal_destinations_match_authoritative_moves_at_all_edges() {
        for source in [
            position(0, 4),
            position(7, 4),
            position(3, 0),
            position(3, 8),
        ] {
            let board = partial_board(
                &[
                    (1, Player::White, Piece::Private, source.row, source.col),
                    (2, Player::Black, Piece::Flag, 7, 8),
                ],
                Player::White,
            );
            let view = board.to_player_view(Player::White);
            let destinations = view.legal_move_destinations(source);
            let expected_count =
                if source.row == 0 || source.row == 7 || source.col == 0 || source.col == 8 {
                    3
                } else {
                    4
                };
            assert_eq!(destinations.len(), expected_count, "edge {source:?}");
            assert_destinations_match_authoritative(&board, source, &destinations);
        }
    }

    #[test]
    fn player_view_legal_destinations_obey_turn_visibility_and_occupancy() {
        let board = partial_board(
            &[
                (1, Player::White, Piece::Private, 0, 0),
                (2, Player::White, Piece::Spy, 0, 1),
                (3, Player::Black, Piece::Flag, 1, 0),
            ],
            Player::White,
        );
        let view = board.to_player_view(Player::White);
        let destinations = view.legal_move_destinations(position(0, 0));
        assert_eq!(
            destinations,
            vec![LegalMoveDestination {
                position: position(1, 0),
                occupancy: LegalMoveOccupancy::Opponent,
            }]
        );
        assert_destinations_match_authoritative(&board, position(0, 0), &destinations);

        let json = serde_json::to_value((&view, &destinations)).expect("serialize guidance");
        assert_eq!(json[1][0]["occupancy"], "Opponent");
        let opponent_piece = json[0]["pieces"]
            .as_array()
            .expect("pieces array")
            .iter()
            .find(|piece| piece["owner"] == "Black")
            .expect("hidden opponent view");
        assert_eq!(opponent_piece["piece"]["visibility"], "hidden");
        assert!(opponent_piece["piece"]["piece"].get("rank").is_none());
        assert!(json[1][0].get("piece").is_none());

        assert!(!view
            .legal_move_destinations(position(0, 0))
            .iter()
            .any(|destination| destination.position == position(0, 1)));
        assert!(view.legal_move_destinations(position(7, 8)).is_empty());
        assert!(view.legal_move_destinations(position(8, 0)).is_empty());

        let wrong_turn = partial_board(&[(1, Player::White, Piece::Private, 2, 2)], Player::Black)
            .to_player_view(Player::White);
        assert!(wrong_turn
            .legal_move_destinations(position(2, 2))
            .is_empty());

        let mut pending_draw_board = board.clone();
        pending_draw_board.state = GameState::InProgress {
            turn: Player::White,
            pending_draw: Some(Player::White),
            flag_grace: None,
        };
        assert!(pending_draw_board
            .to_player_view(Player::White)
            .legal_move_destinations(position(0, 0))
            .is_empty());
    }

    fn assert_destinations_match_authoritative(
        board: &BoardState,
        from: Position,
        destinations: &[LegalMoveDestination],
    ) {
        let guided: std::collections::BTreeSet<_> = destinations
            .iter()
            .map(|destination| destination.position)
            .collect();
        for to in [
            from.row.checked_sub(1).map(|row| position(row, from.col)),
            from.row
                .checked_add(1)
                .and_then(|row| Position::new(row, from.col)),
            from.col.checked_sub(1).map(|col| position(from.row, col)),
            from.col
                .checked_add(1)
                .and_then(|col| Position::new(from.row, col)),
        ]
        .into_iter()
        .flatten()
        .filter(|to| to.row < ROWS && to.col < COLS)
        {
            let mut candidate = board.clone();
            let accepted = candidate
                .apply_action(GameAction::Move {
                    player: Player::White,
                    from,
                    to,
                })
                .is_ok();
            assert_eq!(guided.contains(&to), accepted, "move {from:?} -> {to:?}");
        }
    }
}
