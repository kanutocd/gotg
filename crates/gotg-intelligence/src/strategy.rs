//! Combatant roles and opening strategies.
//!
//! These are playing heuristics, not rules, so they live outside `gotg-core`.
//! They follow the role and strategy descriptions in
//! <https://en.wikipedia.org/wiki/Game_of_the_Generals>.

use crate::{CandidatePlacement, ManualPlacement, PlacementSource};
use gotg_core::{Piece, Player, Position, ROSTER};
use rand::{seq::SliceRandom, Rng};

/// Tactical function of a piece.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PieceRole {
    /// The two Spies, which counter officers.
    Spy,
    /// Five- and four-star Generals, which lead attacks and ambushes.
    Killer,
    /// Three-star General down to Major, which take over from the Killers.
    Sweeper,
    /// Captain down to Sergeant, which test unidentified enemy pieces.
    Prober,
    /// The six Privates, which hunt Spies and the Flag.
    Private,
    /// The Flag, which must be protected.
    Flag,
}

impl PieceRole {
    /// The role of a piece.
    pub fn of(piece: Piece) -> Self {
        use Piece::*;
        match piece {
            Spy => Self::Spy,
            General5Star | General4Star => Self::Killer,
            General3Star | General2Star | General1Star | Colonel | LtColonel | Major => {
                Self::Sweeper
            }
            Captain | FirstLieutenant | SecondLieutenant | Sergeant => Self::Prober,
            Private => Self::Private,
            Flag => Self::Flag,
        }
    }

    fn is_strong(self) -> bool {
        matches!(self, Self::Killer | Self::Sweeper)
    }
}

/// An opening formation style.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeploymentStrategy {
    /// Strong pieces form a shield across the front.
    LinearAssault,
    /// Strong pieces mass on one flank, with the Flag behind them.
    Blitzkrieg,
    /// A strong center group with a few strong pieces on the flanks.
    BanzaiCharge,
    /// Generals and Spies clumped in the center around a rear Flag.
    SlowMovingShield,
    /// Unsupported Generals up front to break into enemy lines.
    RampagingBulls,
    /// Small fixed strong points with Privates on their corners.
    Strongholds,
    /// Two mixed, mobile attack groups.
    ClusteredTaskForces,
    /// Strong pieces spread across the board with room to move.
    DistributedDefense,
}

impl DeploymentStrategy {
    /// The name shown to players.
    pub fn name(self) -> &'static str {
        match self {
            Self::LinearAssault => "Linear Assault",
            Self::Blitzkrieg => "Blitzkrieg",
            Self::BanzaiCharge => "Banzai Charge",
            Self::SlowMovingShield => "Slow-Moving Shield",
            Self::RampagingBulls => "Rampaging Bulls",
            Self::Strongholds => "Strongholds",
            Self::ClusteredTaskForces => "Clustered Task Forces",
            Self::DistributedDefense => "Distributed Defense",
        }
    }

    /// Every strategy, the basic four first.
    pub const ALL: [Self; 8] = [
        Self::LinearAssault,
        Self::Blitzkrieg,
        Self::BanzaiCharge,
        Self::SlowMovingShield,
        Self::RampagingBulls,
        Self::Strongholds,
        Self::ClusteredTaskForces,
        Self::DistributedDefense,
    ];
}

/// A home square relative to its owner: depth 0 is the back row, 2 the front.
/// Columns are mirrored when the strategy's strong flank is on the right.
#[derive(Clone, Copy)]
struct Square {
    depth: i32,
    col: i32,
}

fn square(player: Player, position: Position, mirrored: bool) -> Square {
    let row = i32::from(position.row);
    let col = i32::from(position.col);
    Square {
        depth: if player == Player::White {
            row
        } else {
            7 - row
        },
        col: if mirrored { 8 - col } else { col },
    }
}

/// How well `role` suits `at`, given the pieces already placed.
fn affinity(
    strategy: DeploymentStrategy,
    role: PieceRole,
    at: Square,
    placed: &[(PieceRole, Square)],
) -> i32 {
    use DeploymentStrategy as S;
    use PieceRole as R;
    let Square { depth, col } = at;
    let center = 4 - (col - 4).abs();
    let near = |wanted: fn(PieceRole) -> bool, orthogonal: bool| {
        placed
            .iter()
            .filter(|(other, square)| {
                let rows = (square.depth - depth).abs();
                let cols = (square.col - col).abs();
                wanted(*other)
                    && if orthogonal {
                        rows + cols == 1
                    } else {
                        rows == 1 && cols == 1
                    }
            })
            .count() as i32
    };
    // Nearness to the closest of a strategy's group centers.
    let group = |centers: &[i32]| 3 - centers.iter().map(|c| (col - c).abs()).min().unwrap_or(3);

    // Every strategy hides the Flag at the back behind cover.
    if role == R::Flag {
        let lane = match strategy {
            S::Blitzkrieg => -col,
            S::SlowMovingShield => center,
            _ => 0,
        };
        return (2 - depth) * 12 + lane * 2;
    }
    let cover = if role == R::Private {
        near(|r| r == R::Flag, true) * 6
    } else {
        0
    };
    let shape = match strategy {
        S::LinearAssault => {
            if role.is_strong() {
                depth * 6
            } else {
                (2 - depth) * 3
            }
        }
        S::Blitzkrieg => {
            if role.is_strong() {
                (8 - col) * 2 + depth * 3
            } else {
                col
            }
        }
        S::BanzaiCharge => match role {
            R::Killer => center * 3 + depth * 2,
            R::Sweeper => depth * 3 + if center >= 3 || center == 0 { 6 } else { 0 },
            _ => (2 - depth) * 2,
        },
        S::SlowMovingShield => match role {
            R::Killer => center * 4 + if depth == 1 { 6 } else { 0 },
            R::Spy => center * 3 + if depth == 1 { 4 } else { 0 },
            R::Sweeper => center * 2 + depth,
            _ => -center,
        },
        S::RampagingBulls => match role {
            R::Killer => depth * 8 - near(PieceRole::is_strong, true) * 6,
            R::Sweeper => depth * 2 - near(|r| r == R::Killer, true) * 6,
            _ => (2 - depth) * 2,
        },
        S::Strongholds => {
            let cluster = group(&[1, 4, 7]);
            match role {
                R::Killer => cluster * 3 + if depth == 1 { 6 } else { 0 },
                R::Sweeper => cluster * 3 + near(PieceRole::is_strong, true) * 2,
                R::Private => near(PieceRole::is_strong, false) * 4,
                R::Spy => cluster * 2 + (2 - depth) * 2,
                _ => depth * 4 - cluster,
            }
        }
        S::ClusteredTaskForces => {
            let cluster = group(&[2, 6]);
            match role {
                R::Killer => cluster * 4 + depth * 2,
                R::Sweeper | R::Spy | R::Private => {
                    cluster * 2 + near(|r| r == R::Killer, true) * 3
                }
                _ => depth - cluster,
            }
        }
        S::DistributedDefense => {
            if role.is_strong() {
                let rear = if role == R::Sweeper { 2 - depth } else { depth };
                rear * 2 - near(PieceRole::is_strong, true) * 5
            } else {
                depth * 2
            }
        }
    };
    shape + cover
}

/// Places the pieces `manual` leaves open, square by square, following
/// `strategy`. Returns the placements and how well they fit it.
pub(crate) fn formation<R: Rng + ?Sized>(
    player: Player,
    manual: &[ManualPlacement],
    strategy: DeploymentStrategy,
    mirrored: bool,
    rng: &mut R,
) -> (Vec<CandidatePlacement>, i32) {
    let mut remaining = ROSTER.to_vec();
    let mut placed = Vec::with_capacity(ROSTER.len());
    let mut result = Vec::with_capacity(ROSTER.len());
    for placement in manual {
        if let Some(index) = remaining.iter().position(|piece| *piece == placement.piece) {
            remaining.remove(index);
        }
        placed.push((
            PieceRole::of(placement.piece),
            square(player, placement.position, mirrored),
        ));
        result.push(CandidatePlacement {
            piece: placement.piece,
            position: placement.position,
            source: PlacementSource::Manual,
        });
    }
    // The Flag first so cover can form around it, then strongest roles.
    remaining.shuffle(rng);
    remaining.sort_by_key(|piece| match PieceRole::of(*piece) {
        PieceRole::Flag => 0,
        PieceRole::Killer => 1,
        PieceRole::Sweeper => 2,
        PieceRole::Spy => 3,
        PieceRole::Private => 4,
        PieceRole::Prober => 5,
    });

    let start_row = if player == Player::White { 0 } else { 5 };
    let mut open: Vec<_> = (start_row..start_row + 3)
        .flat_map(|row| (0..9).map(move |col| Position { row, col }))
        .filter(|position| !manual.iter().any(|taken| taken.position == *position))
        .collect();
    let mut fit = 0;
    for piece in remaining {
        let role = PieceRole::of(piece);
        open.shuffle(rng);
        // Noise keeps one strategy from always producing the same layout.
        let Some((index, value, _)) = open
            .iter()
            .enumerate()
            .map(|(index, position)| {
                let at = square(player, *position, mirrored);
                let value = affinity(strategy, role, at, &placed);
                (index, value, value + rng.gen_range(0..6))
            })
            .max_by_key(|(_, _, noisy)| *noisy)
        else {
            break;
        };
        let position = open.swap_remove(index);
        fit += value;
        placed.push((role, square(player, position, mirrored)));
        result.push(CandidatePlacement {
            piece,
            position,
            source: PlacementSource::Generated,
        });
    }
    close_gaps(player, &mut result);
    keep_forward(player, &mut result, Piece::Spy, MIN_FORWARD_SPIES);
    keep_forward(player, &mut result, Piece::Private, MIN_FORWARD_PRIVATES);
    (result, fit)
}

/// Longest run of empty home squares allowed within a row.
const MAX_GAP: usize = 2;
/// Pieces kept off the back row, whatever the strategy.
const MIN_FORWARD_SPIES: usize = 1;
const MIN_FORWARD_PRIVATES: usize = 3;

/// The start of the first run of empty squares longer than [`MAX_GAP`].
fn first_gap(player: Player, placements: &[CandidatePlacement]) -> Option<Position> {
    let start_row = if player == Player::White { 0 } else { 5 };
    (start_row..start_row + 3).find_map(|row| {
        let mut run = 0;
        (0..9).find_map(|col| {
            let taken = placements
                .iter()
                .any(|placed| placed.position == Position { row, col });
            run = if taken { 0 } else { run + 1 };
            (run > MAX_GAP).then(|| Position { row, col: col - 1 })
        })
    })
}

/// Moves generated pieces into long gaps without opening new ones. Manual
/// pieces and the Flag stay where they are.
fn close_gaps(player: Player, placements: &mut [CandidatePlacement]) {
    // Six squares are empty, so a few moves always suffice.
    for _ in 0..6 {
        let Some(target) = first_gap(player, placements) else {
            return;
        };
        let movable = (0..placements.len()).find(|&index| {
            let placed = &placements[index];
            if placed.source != PlacementSource::Generated || placed.piece == Piece::Flag {
                return false;
            }
            let mut trial = placements.to_vec();
            trial[index].position = target;
            gap_count(player, &trial) < gap_count(player, placements)
        });
        let Some(index) = movable else { return };
        placements[index].position = target;
    }
}

/// Empty squares beyond [`MAX_GAP`] in each run, summed over the home rows.
fn gap_count(player: Player, placements: &[CandidatePlacement]) -> usize {
    let start_row = if player == Player::White { 0 } else { 5 };
    (start_row..start_row + 3)
        .map(|row| {
            let mut run = 0;
            (0..9)
                .filter(|&col| {
                    let taken = placements
                        .iter()
                        .any(|placed| placed.position == Position { row, col });
                    run = if taken { 0 } else { run + 1 };
                    run > MAX_GAP
                })
                .count()
        })
        .sum()
}

/// Swaps back-row pieces of one rank with forward pieces until at least
/// `wanted` of them are off the back row. Only generated pieces swap, so
/// occupancy does not change.
fn keep_forward(player: Player, placements: &mut [CandidatePlacement], rank: Piece, wanted: usize) {
    let back_row = if player == Player::White { 0 } else { 7 };
    loop {
        let forward = placements
            .iter()
            .filter(|placed| placed.piece == rank && placed.position.row != back_row)
            .count();
        if forward >= wanted {
            return;
        }
        let back = placements.iter().position(|placed| {
            placed.piece == rank
                && placed.position.row == back_row
                && placed.source == PlacementSource::Generated
        });
        // Give up the least important forward piece first.
        let front = (0..placements.len())
            .filter(|&index| {
                let placed = &placements[index];
                placed.source == PlacementSource::Generated
                    && placed.position.row != back_row
                    && !matches!(placed.piece, Piece::Spy | Piece::Private | Piece::Flag)
            })
            .min_by_key(|&index| match PieceRole::of(placements[index].piece) {
                PieceRole::Prober => 0,
                PieceRole::Sweeper => 1,
                _ => 2,
            });
        let (Some(back), Some(front)) = (back, front) else {
            return;
        };
        let position = placements[back].position;
        placements[back].position = placements[front].position;
        placements[front].position = position;
    }
}
