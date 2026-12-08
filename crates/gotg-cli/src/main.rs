use gotg_core::{
    BoardState, ChallengeResult, GameState, Piece, PieceId, PlacedPiece, Player, Position,
};
use std::io::{self, Write};

fn main() {
    let mut board = match BoardState::setup(demo_armies(), Player::White) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("setup failed: {e}");
            return;
        }
    };
    loop {
        let (turn, pending_draw) = match board.state() {
            GameState::Finished(reason) => {
                println!("Game over: {reason:?}");
                break;
            }
            GameState::InProgress {
                turn, pending_draw, ..
            } => (*turn, *pending_draw),
            GameState::Setup => break,
        };
        let viewer = pending_draw.map(Player::opponent).unwrap_or(turn);
        print!("\x1b[2J\x1b[HPass the device to {viewer:?}, then press Enter...");
        if io::stdout().flush().is_err() {
            break;
        }
        let mut ready = String::new();
        if io::stdin().read_line(&mut ready).is_err() {
            break;
        }
        print!("\x1b[2J\x1b[H");
        println!("{}", render(&board, viewer));
        if let Some(offerer) = pending_draw {
            println!("{offerer:?} offered a draw. Enter 'a' to accept or 'r' to reject.");
        } else {
            println!("{turn:?} to move: row col row col; 'd' offers a draw; 'q' quits");
        }
        print!("> ");
        if io::stdout().flush().is_err() {
            break;
        }
        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() {
            break;
        }
        if input.trim() == "q" {
            break;
        }
        match input.trim() {
            "d" if pending_draw.is_none() => {
                if let Err(e) = board.offer_draw(turn) {
                    eprintln!("Draw offer rejected: {e}");
                }
                continue;
            }
            "a" if pending_draw.is_some() => {
                if let Err(e) = board.respond_draw(viewer, true) {
                    eprintln!("Draw response rejected: {e}");
                }
                continue;
            }
            "r" if pending_draw.is_some() => {
                if let Err(e) = board.respond_draw(viewer, false) {
                    eprintln!("Draw response rejected: {e}");
                }
                continue;
            }
            _ => {}
        }
        if pending_draw.is_some() {
            eprintln!("Respond with 'a' to accept or 'r' to reject the draw");
            continue;
        }
        let values: Vec<u8> = input
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        if values.len() != 4 {
            eprintln!("Enter four coordinates: from-row from-col to-row to-col");
            continue;
        }
        let (Some(from), Some(to)) = (
            Position::new(values[0], values[1]),
            Position::new(values[2], values[3]),
        ) else {
            eprintln!("Coordinates are outside the board");
            continue;
        };
        if let GameState::InProgress { turn, .. } = board.state().clone() {
            match board.move_piece(turn, from, to) {
                Ok(Some(ChallengeResult::AttackerWins)) => {
                    println!("Challenge result: attacker wins.")
                }
                Ok(Some(ChallengeResult::DefenderWins)) => {
                    println!("Challenge result: defender wins.")
                }
                Ok(Some(ChallengeResult::BothEliminated)) => {
                    println!("Challenge result: both pieces are eliminated.")
                }
                Ok(None) => {}
                Err(e) => eprintln!("Move rejected: {e}"),
            }
        }
    }
}
fn render(board: &BoardState, viewer: Player) -> String {
    let mut output = String::new();
    output.push_str("    0 1 2 3 4 5 6 7 8\n");
    for row in (0..8).rev() {
        output.push_str(&format!("{row} "));
        for col in 0..9 {
            let p = board.pieces().find(|p| p.position == Position { row, col });
            match p {
                Some(p) if p.owner == viewer => output.push_str(&format!("{:?} ", p.piece)),
                Some(_) => output.push_str("?? "),
                None => output.push_str(". "),
            }
        }
        output.push('\n');
    }
    output
}
fn demo_armies() -> Vec<PlacedPiece> {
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
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_display_shows_only_the_viewers_ranks() {
        let board = BoardState::setup(demo_armies(), Player::White).expect("valid demo armies");
        let white_view = render(&board, Player::White);
        let black_view = render(&board, Player::Black);
        assert!(white_view.contains("General5Star"));
        assert_eq!(white_view.matches("General4Star").count(), 1);
        assert_eq!(white_view.matches("??").count(), 21);
        assert!(black_view.contains("General5Star"));
        assert_eq!(black_view.matches("General4Star").count(), 1);
        assert_eq!(black_view.matches("??").count(), 21);
        assert!(white_view.starts_with("    0 1 2 3 4 5 6 7 8"));
    }
}
