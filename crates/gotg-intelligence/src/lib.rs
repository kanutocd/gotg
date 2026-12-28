//! Player-safe, reproducible strategy policies for Game of the Generals.
//!
//! This crate proposes deployments and actions; `gotg-core` remains the
//! authority for setup validation and game transitions. Policy inputs are
//! limited to player-visible views, public observations, and the player's own
//! deployment choices.

mod intel;
mod strategy;

use intel::Intel;
pub use strategy::{DeploymentStrategy, PieceRole};

use gotg_core::{
    validate_deployment, ChallengeResult, GameAction, GameError, GameRecorder, GameState,
    GameTransition, LegalMoveOccupancy, MaskedPiece, Piece, PieceId, Player, PlayerView, Position,
    ViewGameState, ROSTER,
};
use rand::{rngs::StdRng, seq::SliceRandom, SeedableRng};
use thiserror::Error;

/// Maximum number of candidates considered by one policy decision.
///
/// The value cannot be zero, so policy calls always have a finite, non-empty
/// budget. The Practice policy caps it at [`MAX_CANDIDATE_LIMIT`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateBudget(usize);

/// Largest candidate budget accepted by this crate.
pub const MAX_CANDIDATE_LIMIT: usize = 256;

/// Strategy profile used by both deployment and move proposals.
///
/// These are policy presets, not game rules or ratings. All profiles use the
/// same player-visible inputs and candidate budget.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum IntelligenceLevel {
    /// A simple forward-progress baseline.
    #[default]
    Practice,
    /// Adds rank-aware positioning and basic formation structure.
    Standard,
    /// Adds public challenge-history adjustment and broader formation scoring.
    Strong,
}

impl CandidateBudget {
    /// Creates a candidate budget if it is in `1..=MAX_CANDIDATE_LIMIT`.
    pub const fn new(limit: usize) -> Option<Self> {
        if limit > 0 && limit <= MAX_CANDIDATE_LIMIT {
            Some(Self(limit))
        } else {
            None
        }
    }

    /// Returns the configured finite candidate limit.
    pub const fn limit(self) -> usize {
        self.0
    }
}

impl Default for CandidateBudget {
    fn default() -> Self {
        Self(32)
    }
}

/// A piece and square manually selected by the player before smart fill.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualPlacement {
    /// The player's own piece rank.
    pub piece: Piece,
    /// A square in the player's home zone.
    pub position: Position,
}

/// Identifies whether a candidate placement came from the player or policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlacementSource {
    /// The player placed this piece; rerolls preserve it.
    Manual,
    /// The current policy candidate supplied this piece.
    Generated,
}

/// One placement in a reviewed deployment candidate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidatePlacement {
    /// Piece rank, visible to its owner during deployment.
    pub piece: Piece,
    /// Home-zone square.
    pub position: Position,
    /// Provenance used by a client to preserve manual placements on reroll.
    pub source: PlacementSource,
}

/// A complete, validated formation preview. It is not accepted or submitted.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeploymentCandidate {
    /// All 21 placements, including preserved manual placements.
    pub placements: Vec<CandidatePlacement>,
    /// Seed used to reproduce this candidate.
    pub seed: u64,
    /// Candidate ordinal. Increment this to request another candidate.
    pub ordinal: u64,
}

/// Public-safe information about one event already observed by a player.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PublicObservation {
    /// Accepted action, which contains no piece rank.
    pub action: GameAction,
    /// Public challenge outcome, if the action challenged a piece.
    pub challenge: Option<ChallengeResult>,
    /// Opaque IDs removed by the action.
    pub removed: Vec<PieceId>,
}

/// Errors returned when a policy cannot produce a usable proposal.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum IntelligenceError {
    /// Manual placements are duplicated, outside the home zone, or exceed the roster.
    #[error("manual placements are not a valid subset of the player's deployment")]
    InvalidManualPlacements,
    /// The supplied view is not an active turn for its viewer.
    #[error("player view does not describe the viewer's active turn")]
    NotPlayerTurn,
    /// The supplied view contains no legal move for its active player.
    #[error("the player view contains no legal move")]
    NoLegalMove,
    /// Core validation rejected a generated complete formation.
    #[error("generated deployment failed core validation: {0}")]
    InvalidGeneratedDeployment(GameError),
}

/// Seeded, finite-budget baseline intelligence suitable for practice.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PracticePolicy {
    seed: u64,
    budget: CandidateBudget,
    level: IntelligenceLevel,
}

/// Board occupant for a spectator frame. It intentionally has no rank field.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SpectatorPiece {
    /// Opaque identity suitable for stable rendering only.
    pub id: PieceId,
    /// Owning side, which is public.
    pub owner: Player,
    /// Public position.
    pub position: Position,
}

/// Rank-free snapshot intended for a live agent-versus-agent spectator.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpectatorFrame {
    /// Version of this frame shape.
    pub version: u16,
    /// Public game lifecycle and turn.
    pub state: ViewGameState,
    /// Public piece positions and owners, without ranks.
    pub pieces: Vec<SpectatorPiece>,
    /// Public result of the most recent action, if any.
    pub last_transition: Option<GameTransition>,
}

/// Piece data for the local agent-versus-agent demo display.
///
/// This type intentionally includes true ranks so a local viewer can see both
/// armies. It must not be sent to a network client or used as a policy input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DemoDisplayPiece {
    /// Stable identity for rendering.
    pub id: PieceId,
    /// Owning side.
    pub owner: Player,
    /// True rank, exposed only to the local demo display.
    pub rank: Piece,
    /// Current board coordinate.
    pub position: Position,
}

/// Full-rank frame specifically for displaying a local agent-versus-agent demo.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoDisplayFrame {
    /// Version of this local display frame shape.
    pub version: u16,
    /// Game lifecycle and turn state.
    pub state: ViewGameState,
    /// Both armies, including ranks, for the local spectator display.
    pub pieces: Vec<DemoDisplayPiece>,
    /// Result of the most recent action.
    pub last_transition: Option<GameTransition>,
}

/// Result of one accepted agent turn in a local autoplay demo.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DemoStep {
    /// Rank-free spectator snapshot after the accepted action.
    pub frame: SpectatorFrame,
    /// Player who just acted.
    pub actor: Player,
}

/// Errors from local agent match orchestration.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum MatchError {
    /// Core rejected a deployment or action.
    #[error("core rejected match operation: {0}")]
    Core(#[from] GameError),
    /// The requested human side is controlled by the agent.
    #[error("action is not from the human side")]
    NotHumanSide,
    /// A policy failed to produce a move.
    #[error("agent could not choose a move: {0}")]
    Policy(#[from] IntelligenceError),
    /// The game has ended and has no active turn.
    #[error("match has finished")]
    Finished,
}

/// Local match between a human side and one practice agent.
///
/// This runner keeps the complete recorder private. The human receives only
/// their `PlayerView`; the agent receives only its own `PlayerView` plus public
/// events. Each accepted move still goes through `GameRecorder`.
pub struct PracticeMatch {
    recorder: GameRecorder,
    human: Player,
    agent: PracticePolicy,
    agent_intel: Intel,
    public_events: Vec<PublicObservation>,
}

/// Local two-agent demo with separate player-safe and display frame APIs.
pub struct AutoplayMatch {
    recorder: GameRecorder,
    policies: [PracticePolicy; 2],
    intel: [Intel; 2],
    public_events: Vec<PublicObservation>,
    last_transition: Option<GameTransition>,
}

impl PracticeMatch {
    /// Starts a validated local match with one human and one practice agent.
    pub fn new(
        white: Vec<gotg_core::PlacedPiece>,
        black: Vec<gotg_core::PlacedPiece>,
        first: Player,
        human: Player,
        seed: u64,
        budget: CandidateBudget,
    ) -> Result<Self, MatchError> {
        Self::new_with_level(
            white,
            black,
            first,
            human,
            seed,
            budget,
            IntelligenceLevel::Practice,
        )
    }

    /// Starts a validated local match with a human and the selected policy level.
    pub fn new_with_level(
        white: Vec<gotg_core::PlacedPiece>,
        black: Vec<gotg_core::PlacedPiece>,
        first: Player,
        human: Player,
        seed: u64,
        budget: CandidateBudget,
        level: IntelligenceLevel,
    ) -> Result<Self, MatchError> {
        let recorder = GameRecorder::new(white.into_iter().chain(black).collect(), first)?;
        Ok(Self {
            recorder,
            human,
            agent: PracticePolicy::with_level(seed, budget, level),
            agent_intel: Intel::default(),
            public_events: Vec::new(),
        })
    }

    /// Returns the human's redacted view.
    pub fn human_view(&self) -> PlayerView {
        self.recorder.board().to_player_view(self.human)
    }

    /// Applies a human action through the core recorder.
    pub fn human_action(&mut self, action: GameAction) -> Result<GameTransition, MatchError> {
        let player = action_player(&action);
        if player != self.human {
            return Err(MatchError::NotHumanSide);
        }
        let before = self.recorder.board().to_player_view(self.human.opponent());
        let transition = self.recorder.apply_action(action)?;
        self.agent_intel.observe(&before, &transition);
        self.public_events.push(observation_from(&transition));
        Ok(transition)
    }

    /// Lets the agent act if it has the turn, returning `None` otherwise.
    pub fn agent_turn(&mut self) -> Result<Option<GameTransition>, MatchError> {
        let player = self.human.opponent();
        if active_player(self.recorder.board().state()) != Some(player) {
            return Ok(None);
        }
        let view = self.recorder.board().to_player_view(player);
        let action =
            self.agent
                .choose_informed_move(&view, &self.public_events, &self.agent_intel)?;
        let transition = self.recorder.apply_action(action)?;
        self.agent_intel.observe(&view, &transition);
        self.public_events.push(observation_from(&transition));
        Ok(Some(transition))
    }
}

impl AutoplayMatch {
    /// Starts a validated agent-versus-agent game with independently seeded policies.
    pub fn new(
        white: Vec<gotg_core::PlacedPiece>,
        black: Vec<gotg_core::PlacedPiece>,
        first: Player,
        white_seed: u64,
        black_seed: u64,
        budget: CandidateBudget,
    ) -> Result<Self, MatchError> {
        Self::new_with_levels(
            white,
            black,
            first,
            white_seed,
            black_seed,
            budget,
            [IntelligenceLevel::Practice, IntelligenceLevel::Practice],
        )
    }

    /// Starts a validated demo with an independently selected level for each side.
    pub fn new_with_levels(
        white: Vec<gotg_core::PlacedPiece>,
        black: Vec<gotg_core::PlacedPiece>,
        first: Player,
        white_seed: u64,
        black_seed: u64,
        budget: CandidateBudget,
        levels: [IntelligenceLevel; 2],
    ) -> Result<Self, MatchError> {
        let recorder = GameRecorder::new(white.into_iter().chain(black).collect(), first)?;
        Ok(Self {
            recorder,
            policies: [
                PracticePolicy::with_level(white_seed, budget, levels[0]),
                PracticePolicy::with_level(black_seed, budget, levels[1]),
            ],
            intel: Default::default(),
            public_events: Vec::new(),
            last_transition: None,
        })
    }

    /// Returns a rank-free live spectator frame.
    pub fn frame(&self) -> SpectatorFrame {
        spectator_frame(self.recorder.board(), self.last_transition.clone())
    }

    /// Returns both armies with ranks for the local demo display only.
    ///
    /// Keep this frame inside the local presentation path. Policies continue
    /// to receive only their own player-redacted view.
    pub fn demo_display_frame(&self) -> DemoDisplayFrame {
        demo_display_frame(self.recorder.board(), self.last_transition.clone())
    }

    /// Applies one agent action and returns a rank-free frame.
    pub fn step(&mut self) -> Result<DemoStep, MatchError> {
        let actor = active_player(self.recorder.board().state()).ok_or(MatchError::Finished)?;
        let view = self.recorder.board().to_player_view(actor);
        let side = usize::from(actor == Player::Black);
        let action = self.policies[side].choose_informed_move(
            &view,
            &self.public_events,
            &self.intel[side],
        )?;
        let other = self.recorder.board().to_player_view(actor.opponent());
        let transition = self.recorder.apply_action(action)?;
        self.intel[side].observe(&view, &transition);
        self.intel[1 - side].observe(&other, &transition);
        self.public_events.push(observation_from(&transition));
        self.last_transition = Some(transition);
        Ok(DemoStep {
            actor,
            frame: self.frame(),
        })
    }
}

fn active_player(state: &GameState) -> Option<Player> {
    match state {
        GameState::InProgress { turn, .. } => Some(*turn),
        GameState::Setup | GameState::Finished(_) => None,
    }
}

fn action_player(action: &GameAction) -> Player {
    match action {
        GameAction::Move { player, .. }
        | GameAction::OfferDraw { player }
        | GameAction::RespondDraw { player, .. }
        | GameAction::Resign { player } => *player,
    }
}

fn observation_from(transition: &GameTransition) -> PublicObservation {
    PublicObservation {
        action: transition.action.clone(),
        challenge: transition.challenge,
        removed: transition.removed.clone(),
    }
}

fn spectator_frame(
    board: &gotg_core::BoardState,
    last_transition: Option<GameTransition>,
) -> SpectatorFrame {
    let state = match board.state() {
        GameState::Setup => ViewGameState::Setup,
        GameState::InProgress {
            turn, pending_draw, ..
        } => ViewGameState::InProgress {
            turn: *turn,
            pending_draw: *pending_draw,
        },
        GameState::Finished(reason) => ViewGameState::Finished(*reason),
    };
    SpectatorFrame {
        version: 1,
        state,
        pieces: board
            .pieces()
            .map(|piece| SpectatorPiece {
                id: piece.id,
                owner: piece.owner,
                position: piece.position,
            })
            .collect(),
        last_transition,
    }
}

fn demo_display_frame(
    board: &gotg_core::BoardState,
    last_transition: Option<GameTransition>,
) -> DemoDisplayFrame {
    let spectator = spectator_frame(board, last_transition.clone());
    DemoDisplayFrame {
        version: spectator.version,
        state: spectator.state,
        pieces: board
            .pieces()
            .map(|piece| DemoDisplayPiece {
                id: piece.id,
                owner: piece.owner,
                rank: piece.piece,
                position: piece.position,
            })
            .collect(),
        last_transition,
    }
}

impl PracticePolicy {
    /// Creates the Practice policy with an explicit seed and candidate budget.
    pub const fn new(seed: u64, budget: CandidateBudget) -> Self {
        Self {
            seed,
            budget,
            level: IntelligenceLevel::Practice,
        }
    }

    /// Creates a policy at the requested level with a finite candidate budget.
    pub const fn with_level(seed: u64, budget: CandidateBudget, level: IntelligenceLevel) -> Self {
        Self {
            seed,
            budget,
            level,
        }
    }

    /// Returns the policy level.
    pub const fn level(self) -> IntelligenceLevel {
        self.level
    }

    /// Returns the policy's candidate budget.
    pub const fn budget(self) -> CandidateBudget {
        self.budget
    }

    /// Generates a complete formation candidate while preserving manual pieces.
    ///
    /// Pass only player-authored manual placements, not the generated pieces
    /// from the previously previewed candidate. Change `ordinal` to produce a
    /// reproducible reroll. The returned candidate is not accepted or submitted.
    pub fn deployment_candidate(
        self,
        player: Player,
        manual: &[ManualPlacement],
        ordinal: u64,
    ) -> Result<DeploymentCandidate, IntelligenceError> {
        validate_manual(player, manual)?;
        let mut rng = StdRng::seed_from_u64(mix_seed(self.seed, ordinal));
        let strategy = self.deployment_strategy(ordinal);
        let mirrored = mix_seed(self.seed, !ordinal) & 1 == 1;
        let mut best_score = i32::MIN;
        let mut best: Option<Vec<CandidatePlacement>> = None;

        for _ in 0..self.budget.limit() {
            let (candidate, fit) =
                strategy::formation(player, manual, strategy, mirrored, &mut rng);
            let core_placements: Vec<_> = candidate
                .iter()
                .map(|placement| (placement.piece, placement.position))
                .collect();
            validate_deployment(player, &core_placements)
                .map_err(IntelligenceError::InvalidGeneratedDeployment)?;
            let score = fit + score_deployment(player, &candidate, self.level) * 2;
            if score > best_score {
                best_score = score;
                best = Some(candidate);
            }
        }

        // A non-empty, bounded budget always generates at least one candidate.
        match best {
            Some(placements) => Ok(DeploymentCandidate {
                placements,
                seed: self.seed,
                ordinal,
            }),
            None => Err(IntelligenceError::InvalidManualPlacements),
        }
    }

    /// The opening strategy behind the candidate at `ordinal`. Practice always
    /// uses the beginner's Linear Assault; the other levels move to a different
    /// strategy with each ordinal.
    pub fn deployment_strategy(self, ordinal: u64) -> DeploymentStrategy {
        if self.level == IntelligenceLevel::Practice {
            return DeploymentStrategy::LinearAssault;
        }
        let advanced = &DeploymentStrategy::ALL[1..];
        let count = advanced.len() as u64;
        let index = (mix_seed(self.seed, 0x57A7) % count + ordinal % count) % count;
        advanced[index as usize]
    }

    /// Proposes a legal move using only the player's redacted view and public history.
    ///
    /// Candidate generation and scoring use only visible ranks and public outcomes.
    pub fn choose_move(
        self,
        view: &PlayerView,
        public_history: &[PublicObservation],
    ) -> Result<GameAction, IntelligenceError> {
        self.choose_informed_move(view, public_history, &Intel::default())
    }

    /// [`Self::choose_move`] with what this side has learned from challenges.
    fn choose_informed_move(
        self,
        view: &PlayerView,
        public_history: &[PublicObservation],
        intel: &Intel,
    ) -> Result<GameAction, IntelligenceError> {
        let player = view.viewer;
        if !matches!(view.state, ViewGameState::InProgress { turn, pending_draw: None } if turn == player)
        {
            return Err(IntelligenceError::NotPlayerTurn);
        }

        let mut candidates = Vec::new();
        for piece in view
            .pieces
            .iter()
            .filter(|piece| piece.owner == player && matches!(piece.piece, MaskedPiece::Visible(_)))
        {
            for destination in view.legal_move_destinations(piece.position) {
                let rank = match piece.piece {
                    MaskedPiece::Visible(rank) => rank,
                    MaskedPiece::Hidden { .. } => continue,
                };
                candidates.push((
                    piece.position,
                    destination.position,
                    destination.occupancy,
                    rank,
                ));
            }
        }
        if candidates.is_empty() {
            return Err(IntelligenceError::NoLegalMove);
        }
        // Checked before the budget truncates candidates.
        if let Some((from, to, _, _)) = candidates.iter().find(|(_, to, occupancy, rank)| {
            *rank == Piece::Flag
                && *occupancy == LegalMoveOccupancy::Empty
                && wins_by_reaching_end(view, *to)
        }) {
            return Ok(GameAction::Move {
                player,
                from: *from,
                to: *to,
            });
        }

        // The board bounds total legal destinations. Shuffle before truncation
        // so the finite scoring budget does not systematically favor early IDs.
        let mut rng = StdRng::seed_from_u64(self.seed);
        candidates.shuffle(&mut rng);
        candidates.truncate(self.budget.limit());

        let challenge_evidence = if self.level == IntelligenceLevel::Strong {
            challenge_evidence(player, public_history, self.budget)
        } else {
            0
        };
        let defensive = self.level != IntelligenceLevel::Practice && is_defensive(view);
        // Now and then a weak piece advances as if it were strong.
        let bluff = mix_seed(self.seed, public_history.len() as u64).is_multiple_of(4);
        let rate = |(from, to, occupancy, rank): &(_, _, _, _)| {
            let score = score_move(
                player,
                *from,
                *to,
                *occupancy,
                *rank,
                self.level,
                challenge_evidence,
            );
            let score = if defensive {
                score - overreach_penalty(player, *from, *to)
            } else {
                score
            };
            if self.level == IntelligenceLevel::Practice {
                score
            } else {
                score + intel.tactics(view, *from, *to, *rank, bluff)
            }
        };
        let best_score = candidates
            .iter()
            .map(rate)
            .max()
            .ok_or(IntelligenceError::NoLegalMove)?;
        let best: Vec<_> = candidates
            .into_iter()
            .filter(|candidate| rate(candidate) == best_score)
            .collect();
        let mut rng = StdRng::seed_from_u64(mix_seed(self.seed, best_score as u64));
        let (from, to, _, _) = best
            .choose(&mut rng)
            .copied()
            .ok_or(IntelligenceError::NoLegalMove)?;
        Ok(GameAction::Move { player, from, to })
    }
}

/// Whether a Flag moving to `to` wins at once: the far rank, with no adjacent
/// enemy to challenge it. Uses only public positions.
fn wins_by_reaching_end(view: &PlayerView, to: Position) -> bool {
    let goal_row = if view.viewer == Player::White { 7 } else { 0 };
    to.row == goal_row
        && !view.pieces.iter().any(|piece| {
            piece.owner != view.viewer
                && piece.position.row.abs_diff(to.row) + piece.position.col.abs_diff(to.col) == 1
        })
}

fn validate_manual(player: Player, manual: &[ManualPlacement]) -> Result<(), IntelligenceError> {
    let mut remaining = ROSTER.to_vec();
    let mut positions = std::collections::BTreeSet::new();
    for placement in manual {
        let in_home = match player {
            Player::White => placement.position.row <= 2,
            Player::Black => placement.position.row >= 5,
        };
        if !in_home
            || placement.position.row >= 8
            || placement.position.col >= 9
            || !positions.insert(placement.position)
        {
            return Err(IntelligenceError::InvalidManualPlacements);
        }
        let Some(index) = remaining.iter().position(|piece| *piece == placement.piece) else {
            return Err(IntelligenceError::InvalidManualPlacements);
        };
        remaining.remove(index);
    }
    Ok(())
}

fn score_deployment(
    player: Player,
    placements: &[CandidatePlacement],
    level: IntelligenceLevel,
) -> i32 {
    let back_row = if player == Player::White { 0 } else { 7 };
    let Some(flag) = placements
        .iter()
        .find(|placement| placement.piece == Piece::Flag)
    else {
        return i32::MIN;
    };
    let mut score = if flag.position.row == back_row { 4 } else { 0 };
    if flag.position.col == 0 || flag.position.col == 8 {
        score += 2;
    }
    for placement in placements
        .iter()
        .filter(|placement| placement.piece == Piece::Private)
    {
        if flag.position.row.abs_diff(placement.position.row)
            + flag.position.col.abs_diff(placement.position.col)
            == 1
        {
            score += 1;
        }
    }
    if level != IntelligenceLevel::Practice {
        // Prefer a protected Flag and distribute officers across the home zone.
        for placement in placements {
            let distance = flag.position.row.abs_diff(placement.position.row)
                + flag.position.col.abs_diff(placement.position.col);
            if placement.piece == Piece::Spy && distance == 1 {
                score += if level == IntelligenceLevel::Strong {
                    4
                } else {
                    2
                };
            }
        }
        let officer_rows: std::collections::BTreeSet<_> = placements
            .iter()
            .filter(|placement| placement.piece != Piece::Private && placement.piece != Piece::Flag)
            .map(|placement| placement.position.row)
            .collect();
        score += officer_rows.len() as i32
            * if level == IntelligenceLevel::Strong {
                3
            } else {
                1
            };
    }
    if level == IntelligenceLevel::Strong {
        // Avoid packing the strongest officers together; spread them across files.
        let senior: Vec<_> = placements
            .iter()
            .filter(|placement| {
                matches!(
                    placement.piece,
                    Piece::General5Star
                        | Piece::General4Star
                        | Piece::General3Star
                        | Piece::General2Star
                        | Piece::General1Star
                        | Piece::Colonel
                        | Piece::LtColonel
                )
            })
            .collect();
        let distinct_files: std::collections::BTreeSet<_> =
            senior.iter().map(|p| p.position.col).collect();
        score += distinct_files.len() as i32 * 2;
    }
    score
}

fn score_move(
    player: Player,
    from: Position,
    to: Position,
    occupancy: LegalMoveOccupancy,
    rank: Piece,
    level: IntelligenceLevel,
    challenge_evidence: i32,
) -> i32 {
    // Practice move score: forward progress plus small challenge and Flag
    // progress bonuses. Hidden defender ranks are never available here.
    let forward = if player == Player::White {
        to.row as i32 - from.row as i32
    } else {
        from.row as i32 - to.row as i32
    };
    let mut score = forward * 2;
    if occupancy == LegalMoveOccupancy::Opponent {
        score += 1;
    }
    // No tier exposes its Flag as routine progress.
    if rank == Piece::Flag && forward > 0 {
        score -= 3;
    }
    if level != IntelligenceLevel::Practice
        && matches!(
            rank,
            Piece::General5Star | Piece::General4Star | Piece::General3Star
        )
    {
        // Keep important ranks mobile.
        score += 1;
    }
    if level == IntelligenceLevel::Strong && occupancy == LegalMoveOccupancy::Opponent {
        // Evidence is a bounded summary of public outcomes for this player.
        score += challenge_evidence;
    }
    score
}

/// Whether to hold the line: both Killers are gone and the army is
/// outnumbered. Uses own ranks and public piece counts only.
fn is_defensive(view: &PlayerView) -> bool {
    let mut own = 0;
    let mut enemy = 0;
    let mut has_killer = false;
    for piece in &view.pieces {
        if piece.owner != view.viewer {
            enemy += 1;
            continue;
        }
        own += 1;
        if let MaskedPiece::Visible(rank) = piece.piece {
            has_killer |= PieceRole::of(rank) == PieceRole::Killer;
        }
    }
    !has_killer && own < enemy
}

/// Penalty for a defensive side advancing into the enemy's half.
fn overreach_penalty(player: Player, from: Position, to: Position) -> i32 {
    let advances_beyond = if player == Player::White {
        to.row > from.row && to.row >= 4
    } else {
        to.row < from.row && to.row <= 3
    };
    if advances_beyond {
        4
    } else {
        0
    }
}

fn challenge_evidence(
    player: Player,
    history: &[PublicObservation],
    budget: CandidateBudget,
) -> i32 {
    history
        .iter()
        .rev()
        .take(budget.limit())
        .filter_map(|observation| {
            let GameAction::Move { player: actor, .. } = observation.action else {
                return None;
            };
            if actor != player {
                return None;
            }
            match observation.challenge? {
                ChallengeResult::AttackerWins => Some(1),
                ChallengeResult::DefenderWins => Some(-1),
                ChallengeResult::BothEliminated => Some(0),
            }
        })
        .sum::<i32>()
        .clamp(-3, 3)
}

fn mix_seed(seed: u64, value: u64) -> u64 {
    let mut mixed = seed ^ value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gotg_core::{BoardState, GameRecorder, PlacedPiece, ViewPiece};

    fn full_setup(black_ranks_reversed: bool) -> Vec<PlacedPiece> {
        let mut pieces = Vec::with_capacity(42);
        for (player, start_row) in [(Player::White, 0), (Player::Black, 5)] {
            let mut roster = ROSTER.to_vec();
            if player == Player::Black && black_ranks_reversed {
                roster.reverse();
            }
            for (index, piece) in roster.into_iter().enumerate() {
                let position = Position {
                    row: start_row + (index / 9) as u8,
                    col: (index % 9) as u8,
                };
                pieces.push(PlacedPiece {
                    id: PieceId((pieces.len() + 1) as u32),
                    owner: player,
                    piece,
                    position,
                });
            }
        }
        pieces
    }

    #[test]
    fn deployment_is_reproducible_for_seed_and_ordinal() {
        let policy = PracticePolicy::new(0x51A1, CandidateBudget::default());
        let first = policy
            .deployment_candidate(Player::White, &[], 0)
            .expect("valid generated deployment");
        let second = policy
            .deployment_candidate(Player::White, &[], 0)
            .expect("same valid generated deployment");
        assert_eq!(first, second);
    }

    #[test]
    fn deployment_candidate_respects_each_players_home_zone() {
        let policy = PracticePolicy::new(0x51A1, CandidateBudget::default());
        for player in [Player::White, Player::Black] {
            let candidate = policy
                .deployment_candidate(player, &[], 0)
                .expect("valid candidate for each player");
            let placements: Vec<_> = candidate
                .placements
                .iter()
                .map(|placement| (placement.piece, placement.position))
                .collect();
            validate_deployment(player, &placements).expect("candidate is in the home zone");
        }
    }

    #[test]
    fn deployment_reroll_preserves_manual_placements_and_replaces_generated_ones() {
        let policy = PracticePolicy::new(0x51A1, CandidateBudget::default());
        let manual = [ManualPlacement {
            piece: Piece::General5Star,
            position: Position { row: 1, col: 4 },
        }];
        let first = policy
            .deployment_candidate(Player::White, &manual, 0)
            .expect("valid first candidate");
        let reroll = policy
            .deployment_candidate(Player::White, &manual, 1)
            .expect("valid reroll");
        assert_eq!(first.placements.len(), ROSTER.len());
        assert_eq!(reroll.placements.len(), ROSTER.len());
        for candidate in [&first, &reroll] {
            assert!(candidate.placements.iter().any(|placement| {
                placement.piece == manual[0].piece
                    && placement.position == manual[0].position
                    && placement.source == PlacementSource::Manual
            }));
            let placements: Vec<_> = candidate
                .placements
                .iter()
                .map(|placement| (placement.piece, placement.position))
                .collect();
            validate_deployment(Player::White, &placements).expect("candidate is valid");
        }
        assert_ne!(first.placements, reroll.placements);
        assert!(first
            .placements
            .iter()
            .filter(|placement| placement.source == PlacementSource::Generated)
            .all(|placement| placement.position != manual[0].position));
    }

    #[test]
    fn invalid_manual_placement_is_rejected() {
        let policy = PracticePolicy::new(1, CandidateBudget::default());
        let manual = [ManualPlacement {
            piece: Piece::Flag,
            position: Position { row: 4, col: 3 },
        }];
        assert_eq!(
            policy.deployment_candidate(Player::White, &manual, 0),
            Err(IntelligenceError::InvalidManualPlacements)
        );
    }

    #[test]
    fn candidate_budget_rejects_zero_and_values_over_the_cap() {
        assert_eq!(CandidateBudget::new(0), None);
        assert_eq!(CandidateBudget::new(MAX_CANDIDATE_LIMIT + 1), None);
        assert_eq!(CandidateBudget::new(1).map(CandidateBudget::limit), Some(1));
    }

    #[test]
    fn practice_scores_match_documented_deployment_and_move_goals() {
        let safe_flag = [
            CandidatePlacement {
                piece: Piece::Flag,
                position: Position { row: 0, col: 0 },
                source: PlacementSource::Generated,
            },
            CandidatePlacement {
                piece: Piece::Private,
                position: Position { row: 0, col: 1 },
                source: PlacementSource::Generated,
            },
        ];
        let exposed_flag = [CandidatePlacement {
            piece: Piece::Flag,
            position: Position { row: 1, col: 4 },
            source: PlacementSource::Generated,
        }];
        assert!(
            score_deployment(Player::White, &safe_flag, IntelligenceLevel::Practice)
                > score_deployment(Player::White, &exposed_flag, IntelligenceLevel::Practice)
        );
        assert!(
            score_move(
                Player::White,
                Position { row: 1, col: 4 },
                Position { row: 2, col: 4 },
                LegalMoveOccupancy::Empty,
                Piece::Private,
                IntelligenceLevel::Practice,
                0,
            ) > score_move(
                Player::White,
                Position { row: 1, col: 4 },
                Position { row: 1, col: 3 },
                LegalMoveOccupancy::Empty,
                Piece::Private,
                IntelligenceLevel::Practice,
                0,
            )
        );
    }

    #[test]
    fn no_tier_prefers_advancing_its_flag_over_stepping_sideways() {
        for level in [
            IntelligenceLevel::Practice,
            IntelligenceLevel::Standard,
            IntelligenceLevel::Strong,
        ] {
            let score = |row, col| {
                score_move(
                    Player::White,
                    Position { row: 1, col: 4 },
                    Position { row, col },
                    LegalMoveOccupancy::Empty,
                    Piece::Flag,
                    level,
                    0,
                )
            };
            assert!(score(2, 4) < score(1, 3), "{level:?}");
        }
    }

    #[test]
    fn every_tier_takes_a_winning_flag_move() {
        let piece = |id, owner, piece, row, col| ViewPiece {
            id: PieceId(id),
            owner,
            position: Position { row, col },
            piece,
        };
        let view = PlayerView {
            version: 1,
            viewer: Player::White,
            state: ViewGameState::InProgress {
                turn: Player::White,
                pending_draw: None,
            },
            pieces: vec![
                piece(1, Player::White, MaskedPiece::Visible(Piece::Flag), 6, 0),
                piece(2, Player::White, MaskedPiece::Visible(Piece::Private), 1, 4),
                piece(
                    3,
                    Player::Black,
                    MaskedPiece::Hidden { id: PieceId(3) },
                    7,
                    8,
                ),
            ],
        };
        for level in [
            IntelligenceLevel::Practice,
            IntelligenceLevel::Standard,
            IntelligenceLevel::Strong,
        ] {
            // A budget of one shows the win is not lost to truncation.
            let budget = CandidateBudget::new(1).expect("valid budget");
            let action = PracticePolicy::with_level(7, budget, level).choose_move(&view, &[]);
            assert_eq!(
                action,
                Ok(GameAction::Move {
                    player: Player::White,
                    from: Position { row: 6, col: 0 },
                    to: Position { row: 7, col: 0 },
                }),
                "{level:?}"
            );
        }
    }

    #[test]
    fn roles_cover_the_roster() {
        let count = |role| ROSTER.iter().filter(|p| PieceRole::of(**p) == role).count();
        assert_eq!(count(PieceRole::Spy), 2);
        assert_eq!(count(PieceRole::Killer), 2);
        assert_eq!(count(PieceRole::Sweeper), 6);
        assert_eq!(count(PieceRole::Prober), 4);
        assert_eq!(count(PieceRole::Private), 6);
        assert_eq!(count(PieceRole::Flag), 1);
    }

    #[test]
    fn advanced_tiers_rotate_through_legal_strategy_formations() {
        let policy =
            PracticePolicy::with_level(7, CandidateBudget::default(), IntelligenceLevel::Strong);
        for player in [Player::White, Player::Black] {
            let mut seen = Vec::new();
            for ordinal in 0..7 {
                let candidate = policy
                    .deployment_candidate(player, &[], ordinal)
                    .expect("legal formation");
                let flag = candidate
                    .placements
                    .iter()
                    .find(|placed| placed.piece == Piece::Flag)
                    .expect("flag placed");
                assert_eq!(
                    flag.position.row,
                    if player == Player::White { 0 } else { 7 }
                );
                seen.push(policy.deployment_strategy(ordinal));
            }
            for strategy in &DeploymentStrategy::ALL[1..] {
                assert!(seen.contains(strategy), "{strategy:?}");
            }
        }
    }

    #[test]
    fn formations_keep_both_flanks_covered_and_screens_forward() {
        for seed in 0..100 {
            for level in [IntelligenceLevel::Practice, IntelligenceLevel::Strong] {
                for (player, rows, back) in [(Player::White, 0..3, 0), (Player::Black, 5..8, 7)] {
                    let candidate =
                        PracticePolicy::with_level(seed, CandidateBudget::default(), level)
                            .deployment_candidate(player, &[], seed)
                            .expect("legal formation");
                    let forward = |rank| {
                        candidate
                            .placements
                            .iter()
                            .filter(|placed| placed.piece == rank && placed.position.row != back)
                            .count()
                    };
                    assert!(forward(Piece::Spy) >= 1, "seed {seed}");
                    assert!(forward(Piece::Private) >= 3, "seed {seed}");
                    for row in rows {
                        let taken: String = (0..9)
                            .map(|col| {
                                let position = Position { row, col };
                                let used = candidate
                                    .placements
                                    .iter()
                                    .any(|placed| placed.position == position);
                                if used {
                                    'x'
                                } else {
                                    '.'
                                }
                            })
                            .collect();
                        assert!(!taken.contains("..."), "seed {seed} row {row}: {taken}");
                    }
                }
            }
        }
    }

    #[test]
    fn linear_assault_leads_with_strong_pieces() {
        let candidate = PracticePolicy::new(7, CandidateBudget::default())
            .deployment_candidate(Player::White, &[], 0)
            .expect("legal formation");
        let strong_in_front = candidate
            .placements
            .iter()
            .filter(|placed| {
                placed.position.row == 2
                    && matches!(
                        PieceRole::of(placed.piece),
                        PieceRole::Killer | PieceRole::Sweeper
                    )
            })
            .count();
        assert!(strong_in_front >= 6, "{strong_in_front}");
    }

    #[test]
    fn losing_both_killers_while_outnumbered_turns_defensive() {
        let visible = |id, piece| ViewPiece {
            id: PieceId(id),
            owner: Player::White,
            position: Position {
                row: 3,
                col: id as u8,
            },
            piece: MaskedPiece::Visible(piece),
        };
        let mut view = PlayerView {
            version: 1,
            viewer: Player::White,
            state: ViewGameState::InProgress {
                turn: Player::White,
                pending_draw: None,
            },
            pieces: vec![visible(1, Piece::Major), visible(2, Piece::Flag)],
        };
        assert!(!is_defensive(&view), "not outnumbered");
        for id in 4..7 {
            view.pieces.push(ViewPiece {
                id: PieceId(id),
                owner: Player::Black,
                position: Position {
                    row: 5,
                    col: id as u8,
                },
                piece: MaskedPiece::Hidden { id: PieceId(id) },
            });
        }
        assert!(is_defensive(&view));
        view.pieces.push(visible(3, Piece::General5Star));
        assert!(!is_defensive(&view), "a Killer remains");
    }

    fn skirmish(own: Piece) -> PlayerView {
        PlayerView {
            version: 1,
            viewer: Player::White,
            state: ViewGameState::InProgress {
                turn: Player::White,
                pending_draw: None,
            },
            pieces: vec![
                ViewPiece {
                    id: PieceId(1),
                    owner: Player::White,
                    position: Position { row: 3, col: 4 },
                    piece: MaskedPiece::Visible(own),
                },
                ViewPiece {
                    id: PieceId(2),
                    owner: Player::Black,
                    position: Position { row: 4, col: 4 },
                    piece: MaskedPiece::Hidden { id: PieceId(2) },
                },
            ],
        }
    }

    fn attack_value(intel: &Intel, own: Piece) -> i32 {
        intel.tactics(
            &skirmish(own),
            Position { row: 3, col: 4 },
            Position { row: 4, col: 4 },
            own,
            false,
        )
    }

    fn lost_to_enemy(own: Piece) -> Intel {
        let mut intel = Intel::default();
        intel.observe(
            &skirmish(own),
            &GameTransition {
                action: GameAction::Move {
                    player: Player::White,
                    from: Position { row: 3, col: 4 },
                    to: Position { row: 4, col: 4 },
                },
                challenge: Some(ChallengeResult::DefenderWins),
                removed: vec![PieceId(1)],
                game_over: None,
            },
        );
        intel
    }

    #[test]
    fn challenges_narrow_what_an_enemy_piece_can_be() {
        let intel = lost_to_enemy(Piece::General4Star);
        let possible = intel.possible(PieceId(2)).expect("learned something");
        assert!(possible
            .iter()
            .all(|piece| matches!(piece, Piece::General5Star | Piece::Spy)));
        assert!(possible.contains(&Piece::Spy));
    }

    #[test]
    fn probers_probe_and_privates_hunt_suspected_spies() {
        let unknown = Intel::default();
        assert!(attack_value(&unknown, Piece::Captain) > 0);
        assert!(attack_value(&unknown, Piece::General5Star) < 0);
        assert!(attack_value(&unknown, Piece::Flag) < -10);

        let suspect = lost_to_enemy(Piece::General4Star);
        assert!(attack_value(&suspect, Piece::Private) > 0);
        assert!(attack_value(&suspect, Piece::Colonel) < 0);
    }

    #[test]
    fn weak_pieces_bluff_only_on_bluffing_turns() {
        let mut view = skirmish(Piece::Sergeant);
        view.pieces[1].position = Position { row: 5, col: 4 };
        let approach = |bluff| {
            Intel::default().tactics(
                &view,
                Position { row: 3, col: 4 },
                Position { row: 4, col: 4 },
                Piece::Sergeant,
                bluff,
            )
        };
        assert_eq!(approach(false), 0);
        assert!(approach(true) > 0);
    }

    #[test]
    fn tiers_are_reproducible_and_keep_the_same_finite_budget() {
        let budget = CandidateBudget::new(7).expect("valid finite budget");
        for level in [
            IntelligenceLevel::Practice,
            IntelligenceLevel::Standard,
            IntelligenceLevel::Strong,
        ] {
            let policy = PracticePolicy::with_level(123, budget, level);
            assert_eq!(policy.level(), level);
            assert_eq!(policy.budget().limit(), 7);
            assert_eq!(
                policy.deployment_candidate(Player::White, &[], 4),
                policy.deployment_candidate(Player::White, &[], 4)
            );
        }
    }

    #[test]
    fn strong_tier_applies_public_history_evidence() {
        let from = Position { row: 1, col: 4 };
        let history = [PublicObservation {
            action: GameAction::Move {
                player: Player::White,
                from: Position { row: 1, col: 0 },
                to: Position { row: 2, col: 0 },
            },
            challenge: Some(ChallengeResult::DefenderWins),
            removed: vec![PieceId(1)],
        }];
        let neutral = score_move(
            Player::White,
            from,
            Position { row: 1, col: 5 },
            LegalMoveOccupancy::Opponent,
            Piece::Private,
            IntelligenceLevel::Strong,
            0,
        );
        let history_adjusted = score_move(
            Player::White,
            from,
            Position { row: 1, col: 5 },
            LegalMoveOccupancy::Opponent,
            Piece::Private,
            IntelligenceLevel::Strong,
            challenge_evidence(Player::White, &history, CandidateBudget::default()),
        );
        assert_eq!(history_adjusted, neutral - 1);

        let mut over_budget = vec![history[0].clone(); 3];
        over_budget[2].challenge = Some(ChallengeResult::AttackerWins);
        let small_budget = CandidateBudget::new(1).expect("valid budget");
        assert_eq!(
            challenge_evidence(Player::White, &over_budget, small_budget),
            1
        );
    }

    #[test]
    fn move_is_reproducible_legal_and_accepted_by_core() {
        let setup = full_setup(false);
        let board = BoardState::setup(setup.clone(), Player::White).expect("valid board");
        let view = board.to_player_view(Player::White);
        let policy = PracticePolicy::new(42, CandidateBudget::default());
        let action = policy
            .choose_move(&view, &[])
            .expect("active player has a move");
        assert_eq!(
            action,
            policy.choose_move(&view, &[]).expect("same proposal")
        );
        let mut recorder = GameRecorder::new(setup, Player::White).expect("valid recorder");
        recorder
            .apply_action(action)
            .expect("core accepts proposed move");
    }

    #[test]
    fn move_does_not_depend_on_hidden_opponent_ranks() {
        let first_board =
            BoardState::setup(full_setup(false), Player::White).expect("valid first board");
        let second_board =
            BoardState::setup(full_setup(true), Player::White).expect("valid second board");
        let first_view = first_board.to_player_view(Player::White);
        let second_view = second_board.to_player_view(Player::White);
        assert_eq!(first_view, second_view);
        let policy = PracticePolicy::new(99, CandidateBudget::default());
        assert_eq!(
            policy.choose_move(&first_view, &[]),
            policy.choose_move(&second_view, &[])
        );
    }

    #[test]
    fn autoplay_steps_are_reproducible_and_local_demo_frame_shows_both_armies() {
        let make_demo = || {
            AutoplayMatch::new_with_levels(
                full_setup(false)
                    .iter()
                    .filter(|piece| piece.owner == Player::White)
                    .cloned()
                    .collect(),
                full_setup(false)
                    .into_iter()
                    .filter(|piece| piece.owner == Player::Black)
                    .collect(),
                Player::White,
                101,
                202,
                CandidateBudget::default(),
                [IntelligenceLevel::Standard, IntelligenceLevel::Strong],
            )
            .expect("valid demo setup")
        };
        let mut first = make_demo();
        let mut second = make_demo();
        assert_eq!(first.frame(), second.frame());
        let display = first.demo_display_frame();
        assert_eq!(display, second.demo_display_frame());
        assert_eq!(display.pieces.len(), 42);
        assert_eq!(
            display
                .pieces
                .iter()
                .filter(|piece| piece.owner == Player::White)
                .count(),
            21
        );
        assert_eq!(
            display
                .pieces
                .iter()
                .filter(|piece| piece.owner == Player::Black)
                .count(),
            21
        );
        assert!(display
            .pieces
            .iter()
            .any(|piece| piece.owner == Player::White && piece.rank == Piece::Flag));
        assert!(display
            .pieces
            .iter()
            .any(|piece| piece.owner == Player::Black && piece.rank == Piece::Flag));
        for _ in 0..64 {
            match (first.step(), second.step()) {
                (Ok(first_step), Ok(second_step)) => {
                    assert_eq!(first_step, second_step);
                    assert!(first_step.frame.pieces.len() <= 42);
                }
                (Err(MatchError::Finished), Err(MatchError::Finished)) => break,
                (first_result, second_result) => {
                    panic!("deterministic demos diverged: {first_result:?} / {second_result:?}")
                }
            }
        }
        let frame = first.frame();
        assert!(frame.pieces.iter().all(|piece| piece.position.row < 8));
    }

    #[test]
    fn practice_match_exposes_human_view_and_applies_agent_turn_through_core() {
        let setup = full_setup(false);
        let mut game = PracticeMatch::new(
            setup
                .iter()
                .filter(|piece| piece.owner == Player::White)
                .cloned()
                .collect(),
            setup
                .into_iter()
                .filter(|piece| piece.owner == Player::Black)
                .collect(),
            Player::White,
            Player::White,
            42,
            CandidateBudget::default(),
        )
        .expect("valid practice match");
        let view = game.human_view();
        assert!(view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::Black)
            .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
        assert!(game
            .agent_turn()
            .expect("agent has no first turn")
            .is_none());
        let (source, destination) = view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::White)
            .find_map(|piece| {
                view.legal_move_destinations(piece.position)
                    .first()
                    .map(|destination| (piece.position, destination.position))
            })
            .expect("white piece");
        game.human_action(GameAction::Move {
            player: Player::White,
            from: source,
            to: destination,
        })
        .expect("core accepts human move");
        assert!(game
            .agent_turn()
            .expect("core accepts agent move")
            .is_some());
        assert_eq!(game.human_view().viewer, Player::White);
    }
}
