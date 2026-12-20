//! Run seeded tier matchups and print calibration counts.
//!
//! Usage: `cargo run -p gotg-intelligence --example calibrate -- [seed-count]`

use gotg_core::{GameOverReason, Player, ViewGameState};
use gotg_intelligence::{AutoplayMatch, CandidateBudget, IntelligenceLevel, PracticePolicy};

const MAX_STEPS: usize = 500;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seeds: u64 = std::env::args()
        .nth(1)
        .map(|value| value.parse())
        .transpose()?
        .unwrap_or(20);
    if seeds == 0 {
        return Err("seed-count must be greater than zero".into());
    }

    let levels = [
        IntelligenceLevel::Practice,
        IntelligenceLevel::Standard,
        IntelligenceLevel::Strong,
    ];
    println!(
        "seeds per side order: {seeds}; candidate budget: {}",
        CandidateBudget::default().limit()
    );
    println!("white,black,white_wins,black_wins,draws,step_limited,policy_errors");
    for white_level in levels {
        for black_level in levels {
            let mut counts = Counts::default();
            for seed in 0..seeds {
                for first in [Player::White, Player::Black] {
                    let result = run_game(seed, first, white_level, black_level);
                    counts.record(result);
                }
            }
            println!(
                "{white_level:?},{black_level:?},{},{},{},{},{}",
                counts.white_wins,
                counts.black_wins,
                counts.draws,
                counts.step_limited,
                counts.policy_errors
            );
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Outcome {
    Winner(Player),
    Draw,
    StepLimited,
    PolicyError,
}

#[derive(Default)]
struct Counts {
    white_wins: usize,
    black_wins: usize,
    draws: usize,
    step_limited: usize,
    policy_errors: usize,
}

impl Counts {
    fn record(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Winner(Player::White) => self.white_wins += 1,
            Outcome::Winner(Player::Black) => self.black_wins += 1,
            Outcome::Draw => self.draws += 1,
            Outcome::StepLimited => self.step_limited += 1,
            Outcome::PolicyError => self.policy_errors += 1,
        }
    }
}

fn run_game(
    seed: u64,
    first: Player,
    white_level: IntelligenceLevel,
    black_level: IntelligenceLevel,
) -> Outcome {
    let budget = CandidateBudget::default();
    let white = match PracticePolicy::with_level(
        seed.wrapping_mul(2).wrapping_add(101),
        budget,
        white_level,
    )
    .deployment_candidate(Player::White, &[], seed)
    {
        Ok(candidate) => candidate,
        Err(_) => return Outcome::PolicyError,
    };
    let black = match PracticePolicy::with_level(
        seed.wrapping_mul(2).wrapping_add(202),
        budget,
        black_level,
    )
    .deployment_candidate(Player::Black, &[], seed)
    {
        Ok(candidate) => candidate,
        Err(_) => return Outcome::PolicyError,
    };
    let Ok(mut game) = AutoplayMatch::new_with_levels(
        place(Player::White, &white),
        place(Player::Black, &black),
        first,
        seed.wrapping_mul(2).wrapping_add(101),
        seed.wrapping_mul(2).wrapping_add(202),
        budget,
        [white_level, black_level],
    ) else {
        return Outcome::PolicyError;
    };

    for _ in 0..MAX_STEPS {
        match game.step() {
            Ok(step) => {
                if let ViewGameState::Finished(reason) = step.frame.state {
                    return match reason {
                        GameOverReason::FlagCaptured { winner }
                        | GameOverReason::FlagReachedEnd { winner } => Outcome::Winner(winner),
                        GameOverReason::Draw => Outcome::Draw,
                        GameOverReason::Resigned { player } => Outcome::Winner(player.opponent()),
                    };
                }
            }
            Err(_) => return Outcome::PolicyError,
        }
    }
    Outcome::StepLimited
}

fn place(
    player: Player,
    candidate: &gotg_intelligence::DeploymentCandidate,
) -> Vec<gotg_core::PlacedPiece> {
    candidate
        .placements
        .iter()
        .enumerate()
        .map(|(index, placement)| gotg_core::PlacedPiece {
            id: gotg_core::PieceId((usize::from(player == Player::Black) * 21 + index + 1) as u32),
            owner: player,
            piece: placement.piece,
            position: placement.position,
        })
        .collect()
}
