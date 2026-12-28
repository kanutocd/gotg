//! What one side has learned about enemy pieces, and the tactics built on it.
//!
//! Everything here comes from the side's own redacted view and public challenge
//! results, as a human player would remember them.

use crate::PieceRole;
use gotg_core::{
    resolve_challenge, ChallengeResult, GameAction, GameTransition, MaskedPiece, Piece, PieceId,
    PlayerView, Position, ROSTER,
};
use std::collections::BTreeMap;

/// Enemy pieces that have survived a challenge, with the ranks each could be.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Intel {
    possible: BTreeMap<PieceId, Vec<Piece>>,
}

impl Intel {
    /// Narrows an enemy piece after a challenge. `before` is this side's view
    /// from before the action.
    pub(crate) fn observe(&mut self, before: &PlayerView, transition: &GameTransition) {
        let (GameAction::Move { from, to, .. }, Some(result)) =
            (&transition.action, transition.challenge)
        else {
            return;
        };
        let at = |position: Position| before.pieces.iter().find(|p| p.position == position);
        let (Some(attacker), Some(defender)) = (at(*from), at(*to)) else {
            return;
        };
        match (attacker.piece, defender.piece) {
            (MaskedPiece::Visible(own), MaskedPiece::Hidden { .. }) => {
                self.narrow(defender.id, |enemy| resolve_challenge(own, enemy) == result);
            }
            (MaskedPiece::Hidden { .. }, MaskedPiece::Visible(own)) => {
                self.narrow(attacker.id, |enemy| resolve_challenge(enemy, own) == result);
            }
            _ => {}
        }
    }

    fn narrow(&mut self, id: PieceId, keep: impl Fn(Piece) -> bool) {
        self.possible
            .entry(id)
            .or_insert_with(|| ROSTER.to_vec())
            .retain(|piece| keep(*piece));
    }

    /// The ranks `id` could be, repeated by roster count, if anything is known.
    pub(crate) fn possible(&self, id: PieceId) -> Option<&[Piece]> {
        self.possible
            .get(&id)
            .filter(|ranks| !ranks.is_empty())
            .map(Vec::as_slice)
    }

    /// Whether a piece that has shown its strength could be a Spy.
    fn suspected_spy(&self, id: PieceId) -> bool {
        self.possible(id)
            .is_some_and(|ranks| ranks.contains(&Piece::Spy))
    }

    /// Score added to a move for what it risks, hunts, or pretends.
    ///
    /// `bluff` is set on the turns when a weak piece may act like a strong one.
    pub(crate) fn tactics(
        &self,
        view: &PlayerView,
        from: Position,
        to: Position,
        rank: Piece,
        bluff: bool,
    ) -> i32 {
        let enemy_at = |position: Position| {
            view.pieces
                .iter()
                .find(|p| p.owner != view.viewer && p.position == position)
        };
        let role = PieceRole::of(rank);
        if let Some(target) = enemy_at(to) {
            return self.challenge_value(target.id, rank);
        }
        // Quiet moves: close in on Spies, or bluff.
        let neighbors = view.pieces.iter().filter(|p| {
            p.owner != view.viewer
                && p.position.row.abs_diff(to.row) + p.position.col.abs_diff(to.col) == 1
        });
        let mut score = 0;
        for enemy in neighbors {
            if role == PieceRole::Private && self.suspected_spy(enemy.id) {
                score = score.max(3);
            }
            let already_adjacent =
                enemy.position.row.abs_diff(from.row) + enemy.position.col.abs_diff(from.col) == 1;
            if bluff
                && !already_adjacent
                && matches!(role, PieceRole::Private | PieceRole::Prober)
                && self.possible(enemy.id).is_none()
            {
                score = score.max(2);
            }
        }
        score
    }

    fn challenge_value(&self, target: PieceId, rank: Piece) -> i32 {
        let role = PieceRole::of(rank);
        let Some(ranks) = self.possible(target) else {
            return match role {
                // A Flag only survives a challenge against the other Flag.
                PieceRole::Flag => -12,
                // Probers find out what unknown pieces are.
                PieceRole::Prober => 3,
                // Do not gamble the pieces that are hard to replace.
                PieceRole::Killer => -2,
                PieceRole::Spy => -3,
                PieceRole::Sweeper | PieceRole::Private => 0,
            };
        };
        let count = |wanted| {
            ranks
                .iter()
                .filter(|enemy| resolve_challenge(rank, **enemy) == wanted)
                .count() as i32
        };
        let wins = count(ChallengeResult::AttackerWins);
        let losses = count(ChallengeResult::DefenderWins);
        let odds = if losses == 0 && wins > 0 {
            6
        } else if wins == 0 && losses > 0 {
            -8
        } else {
            (wins - losses) * 4 / ranks.len() as i32
        };
        let hunt = if role == PieceRole::Private && ranks.contains(&Piece::Spy) {
            4
        } else {
            0
        };
        odds + hunt
    }
}
