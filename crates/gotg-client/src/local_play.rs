//! Local intelligence play shared by the client apps: practice setup, Smart
//! deployment completion, and the two-agent demo.
//!
//! Apps own rendering, messages, and playback timing. Seeds that differ
//! between apps are passed in.

use crate::{local_piece_id, DeploymentDraft, DeploymentDraftError};
use gotg_core::{PlacedPiece, Player};
use gotg_intelligence::{AutoplayMatch, ManualPlacement, PracticePolicy};
use gotg_protocol::DeploymentPiece;
use thiserror::Error;

pub use gotg_intelligence::{
    CandidateBudget, DemoDisplayFrame, DemoStep, DeploymentStrategy, IntelligenceError,
    IntelligenceLevel, MatchError, PracticeMatch,
};

/// Maximum agent turns a demo plays. This is a presentation limit, not a rule.
pub const AUTOPLAY_STEP_LIMIT: usize = 500;

const SMART_DEPLOYMENT_SEED: u64 = 0x51A1;

/// Why Smart completion of a draft failed. The draft is left unchanged.
#[derive(Debug, Error)]
pub enum SmartDeploymentError {
    /// No candidate could be generated.
    #[error("{0}")]
    Generate(#[from] IntelligenceError),
    /// The candidate could not be applied to the draft.
    #[error("{0}")]
    Apply(#[from] DeploymentDraftError),
}

/// Why a local match could not start.
#[derive(Debug, Error)]
pub enum LocalMatchError {
    /// No deployment could be generated for an agent.
    #[error("{error}")]
    Deployment {
        /// Side whose deployment failed.
        player: Player,
        /// Underlying generation error.
        error: IntelligenceError,
    },
    /// The match rejected the deployments.
    #[error("{0}")]
    Match(#[from] MatchError),
}

/// Completes the draft around its manual placements and applies the result.
/// Returns the applied candidate's ordinal.
pub fn apply_smart_completion(
    draft: &mut DeploymentDraft,
    level: IntelligenceLevel,
    budget: CandidateBudget,
    ordinal: u64,
) -> Result<u64, SmartDeploymentError> {
    let manual: Vec<_> = draft
        .pieces()
        .iter()
        .filter(|placed| !draft.is_automated(placed.position))
        .map(|placed| ManualPlacement {
            piece: placed.piece,
            position: placed.position,
        })
        .collect();
    let candidate = PracticePolicy::with_level(SMART_DEPLOYMENT_SEED, budget, level)
        .deployment_candidate(draft.player(), &manual, ordinal)?;
    let pieces = candidate
        .placements
        .iter()
        .map(|placed| DeploymentPiece {
            piece: placed.piece,
            position: placed.position,
        })
        .collect();
    draft.apply_completion(pieces)?;
    Ok(candidate.ordinal)
}

/// The strategy behind Smart deployment candidate `ordinal` at `level`.
pub fn smart_strategy(level: IntelligenceLevel, ordinal: u64) -> DeploymentStrategy {
    PracticePolicy::with_level(SMART_DEPLOYMENT_SEED, CandidateBudget::default(), level)
        .deployment_strategy(ordinal)
}

/// Starts a human-versus-intelligence match from the human's deployment, with
/// a fresh random seed so the opponent varies from match to match.
pub fn start_practice(
    human: Player,
    human_deployment: &[DeploymentPiece],
    first: Player,
    level: IntelligenceLevel,
    budget: CandidateBudget,
) -> Result<PracticeMatch, LocalMatchError> {
    start_practice_seeded(
        human,
        human_deployment,
        first,
        level,
        budget,
        rand::random(),
    )
}

/// Like [`start_practice`], but the opponent's formation and move choices are
/// reproducible from `seed`.
pub fn start_practice_seeded(
    human: Player,
    human_deployment: &[DeploymentPiece],
    first: Player,
    level: IntelligenceLevel,
    budget: CandidateBudget,
    seed: u64,
) -> Result<PracticeMatch, LocalMatchError> {
    let agent = agent_army(human.opponent(), seed, level, budget, 0)?;
    let human_army = placed(human, human_deployment.iter().cloned());
    let (white, black) = match human {
        Player::White => (human_army, agent),
        Player::Black => (agent, human_army),
    };
    Ok(PracticeMatch::new_with_level(
        white, black, first, human, seed, budget, level,
    )?)
}

/// The two-agent demo before it starts: each side's deployment candidate can
/// be changed independently.
#[derive(Clone, Copy, Debug)]
pub struct DemoSetup {
    first: Player,
    seeds: [u64; 2],
    levels: [IntelligenceLevel; 2],
    budget: CandidateBudget,
    ordinals: [u64; 2],
}

impl DemoSetup {
    /// Both sides begin at their first candidate. Arrays are ordered White,
    /// then Black.
    pub fn new(
        first: Player,
        seeds: [u64; 2],
        levels: [IntelligenceLevel; 2],
        budget: CandidateBudget,
    ) -> Self {
        Self {
            first,
            seeds,
            levels,
            budget,
            ordinals: [0; 2],
        }
    }

    /// The candidate number for `player`, counting from zero.
    pub fn ordinal(&self, player: Player) -> u64 {
        self.ordinals[side(player)]
    }

    /// The strategy behind `player`'s current candidate.
    pub fn strategy(&self, player: Player) -> DeploymentStrategy {
        let index = side(player);
        PracticePolicy::with_level(self.seeds[index], self.budget, self.levels[index])
            .deployment_strategy(self.ordinals[index])
    }

    /// Moves `player` to the next deployment candidate.
    pub fn next_candidate(&mut self, player: Player) {
        let ordinal = &mut self.ordinals[side(player)];
        *ordinal = ordinal.saturating_add(1);
    }

    /// Moves `player` back one candidate, stopping at the first.
    pub fn previous_candidate(&mut self, player: Player) {
        let ordinal = &mut self.ordinals[side(player)];
        *ordinal = ordinal.saturating_sub(1);
    }

    /// An unplayed session with the selected deployments, for preview or play.
    pub fn session(&self) -> Result<AutoplaySession, LocalMatchError> {
        let army = |player: Player| {
            let index = side(player);
            agent_army(
                player,
                self.seeds[index],
                self.levels[index],
                self.budget,
                self.ordinals[index],
            )
        };
        let game = AutoplayMatch::new_with_levels(
            army(Player::White)?,
            army(Player::Black)?,
            self.first,
            self.seeds[0],
            self.seeds[1],
            self.budget,
            self.levels,
        )?;
        Ok(AutoplaySession {
            game,
            steps: 0,
            step_limit: AUTOPLAY_STEP_LIMIT,
        })
    }
}

fn side(player: Player) -> usize {
    usize::from(player == Player::Black)
}

/// A local two-agent demo that stops advancing at its step limit.
pub struct AutoplaySession {
    game: AutoplayMatch,
    steps: usize,
    step_limit: usize,
}

impl AutoplaySession {
    /// Deploys both agents with their first candidates. Arrays are ordered
    /// White, then Black.
    pub fn start(
        first: Player,
        seeds: [u64; 2],
        levels: [IntelligenceLevel; 2],
        budget: CandidateBudget,
    ) -> Result<Self, LocalMatchError> {
        DemoSetup::new(first, seeds, levels, budget).session()
    }

    /// Lowers the step limit, for a shorter demo or a test.
    pub fn with_step_limit(mut self, limit: usize) -> Self {
        self.step_limit = limit.min(AUTOPLAY_STEP_LIMIT);
        self
    }

    /// Plays one agent turn, or returns `None` once the limit is reached.
    pub fn step(&mut self) -> Option<Result<DemoStep, MatchError>> {
        if self.at_step_limit() {
            return None;
        }
        let result = self.game.step();
        if result.is_ok() {
            self.steps += 1;
        }
        Some(result)
    }

    /// Accepted agent turns so far.
    pub fn steps(&self) -> usize {
        self.steps
    }

    /// Whether the presentation limit has been reached.
    pub fn at_step_limit(&self) -> bool {
        self.steps >= self.step_limit
    }

    /// Both armies with ranks, for local display only.
    pub fn demo_display_frame(&self) -> DemoDisplayFrame {
        self.game.demo_display_frame()
    }
}

fn agent_army(
    player: Player,
    seed: u64,
    level: IntelligenceLevel,
    budget: CandidateBudget,
    ordinal: u64,
) -> Result<Vec<PlacedPiece>, LocalMatchError> {
    let candidate = PracticePolicy::with_level(seed, budget, level)
        .deployment_candidate(player, &[], ordinal)
        .map_err(|error| LocalMatchError::Deployment { player, error })?;
    Ok(placed(
        player,
        candidate.placements.iter().map(|placed| DeploymentPiece {
            piece: placed.piece,
            position: placed.position,
        }),
    ))
}

fn placed(player: Player, pieces: impl Iterator<Item = DeploymentPiece>) -> Vec<PlacedPiece> {
    pieces
        .map(|piece| PlacedPiece {
            id: local_piece_id(piece.position),
            owner: player,
            piece: piece.piece,
            position: piece.position,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn budget() -> CandidateBudget {
        CandidateBudget::new(1).expect("valid budget")
    }

    #[test]
    fn smart_completion_keeps_manual_placements() {
        let mut draft = DeploymentDraft::new(Player::White);
        draft
            .place_next(gotg_core::Position { row: 1, col: 4 })
            .expect("home square");
        let manual = draft.pieces()[0].clone();

        let ordinal = apply_smart_completion(&mut draft, IntelligenceLevel::Standard, budget(), 3)
            .expect("candidate applies");

        assert_eq!(ordinal, 3);
        assert_eq!(draft.pieces().len(), 21);
        assert!(draft.pieces().contains(&manual));
    }

    #[test]
    fn practice_starts_for_either_human_side() {
        for human in [Player::White, Player::Black] {
            let mut draft = DeploymentDraft::new(human);
            apply_smart_completion(&mut draft, IntelligenceLevel::Practice, budget(), 0)
                .expect("candidate applies");
            let practice = start_practice(
                human,
                draft.pieces(),
                Player::White,
                IntelligenceLevel::Practice,
                budget(),
            )
            .expect("practice starts");
            assert_eq!(practice.human_view().viewer, human);
        }
    }

    #[test]
    fn practice_seed_reproduces_and_varies_the_opponent() {
        let mut draft = DeploymentDraft::new(Player::White);
        apply_smart_completion(&mut draft, IntelligenceLevel::Practice, budget(), 0)
            .expect("candidate applies");
        let opponent_squares = |seed| {
            let practice = start_practice_seeded(
                Player::White,
                draft.pieces(),
                Player::White,
                IntelligenceLevel::Standard,
                budget(),
                seed,
            )
            .expect("practice starts");
            let mut squares: Vec<_> = practice
                .human_view()
                .pieces
                .iter()
                .filter(|piece| piece.owner == Player::Black)
                .map(|piece| (piece.position.row, piece.position.col))
                .collect();
            squares.sort_unstable();
            squares
        };

        assert_eq!(opponent_squares(1), opponent_squares(1));
        let first = opponent_squares(1);
        assert!((2..10).any(|seed| opponent_squares(seed) != first));
    }

    #[test]
    fn demo_candidates_change_one_side_at_a_time() {
        let mut setup = DemoSetup::new(
            Player::Black,
            [1, 2],
            [IntelligenceLevel::Standard; 2],
            budget(),
        );
        let frame = |setup: &DemoSetup| setup.session().expect("demo builds").demo_display_frame();
        let squares = |setup: &DemoSetup, player| {
            let mut pieces: Vec<_> = frame(setup)
                .pieces
                .iter()
                .filter(|piece| piece.owner == player)
                .map(|piece| (piece.position.row, piece.position.col, piece.rank))
                .collect();
            pieces.sort_by_key(|(row, col, _)| (*row, *col));
            pieces
        };
        let (white, black) = (
            squares(&setup, Player::White),
            squares(&setup, Player::Black),
        );

        setup.previous_candidate(Player::White);
        assert_eq!(setup.ordinal(Player::White), 0);
        setup.next_candidate(Player::White);
        assert_ne!(squares(&setup, Player::White), white);
        assert_eq!(squares(&setup, Player::Black), black);

        setup.previous_candidate(Player::White);
        assert_eq!(squares(&setup, Player::White), white);
    }

    #[test]
    fn autoplay_counts_turns_and_stops_at_the_limit() {
        let mut session = AutoplaySession::start(
            Player::White,
            [1, 2],
            [IntelligenceLevel::Practice; 2],
            budget(),
        )
        .expect("demo starts")
        .with_step_limit(1);

        assert!(matches!(session.step(), Some(Ok(_))));
        assert_eq!(session.steps(), 1);
        let frame = session.demo_display_frame();
        assert!(session.step().is_none());
        assert_eq!(session.demo_display_frame(), frame);
    }
}
