use gotg_core::{
    BoardState, ChallengeResult, GameState, Piece, PieceId, PlacedPiece, Player, Position,
};
use std::collections::BTreeSet;
use std::io::{self, Write};

const ROSTER: [Piece; 21] = [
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

fn main() {
    let mut board = match setup_game() {
        Ok(Some(board)) => board,
        Ok(None) => return,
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
        clear_screen();
        print!("Pass the device to {viewer:?}, then press Enter...");
        if io::stdout().flush().is_err() {
            break;
        }
        let mut ready = String::new();
        if io::stdin().read_line(&mut ready).is_err() {
            break;
        }
        clear_screen();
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
        let Some((from, to)) = parse_move(&input) else {
            eprintln!("Enter four coordinates: from-row from-col to-row to-col");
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

fn setup_game() -> io::Result<Option<BoardState>> {
    let Some(first_player) = choose_first_player()? else {
        return Ok(None);
    };
    let mut placements = Vec::with_capacity(42);
    for player in [Player::White, Player::Black] {
        clear_screen();
        println!("Private deployment for {player:?}.");
        println!("Rows 0–2 belong to White; rows 5–7 belong to Black.");
        println!("Enter to begin, or q to quit.");
        let Some(input) = read_line()? else {
            return Ok(None);
        };
        if input.trim().eq_ignore_ascii_case("q") {
            return Ok(None);
        }
        let mut occupied = BTreeSet::new();
        for (index, piece) in ROSTER.iter().enumerate() {
            loop {
                clear_screen();
                println!("Private deployment for {player:?}");
                println!("Place piece {} of 21: {piece:?}", index + 1);
                println!("Enter a home-zone row and file (for example: 0 3), or q to quit.");
                print!("> ");
                io::stdout().flush()?;
                let Some(input) = read_line()? else {
                    return Ok(None);
                };
                let trimmed = input.trim();
                if trimmed.eq_ignore_ascii_case("q") {
                    return Ok(None);
                }
                let Some(position) = parse_position(trimmed) else {
                    continue;
                };
                let home_row = match player {
                    Player::White => (0..=2).contains(&position.row),
                    Player::Black => (5..=7).contains(&position.row),
                };
                if !home_row || !occupied.insert(position) {
                    continue;
                }
                placements.push(PlacedPiece {
                    id: PieceId((usize::from(player == Player::Black) * 21 + index) as u32),
                    owner: player,
                    piece: *piece,
                    position,
                });
                break;
            }
        }
        clear_screen();
        println!("{player:?} deployment saved. Pass the device before setup continues.");
        print!("Press Enter to continue...");
        io::stdout().flush()?;
        if read_line()?.is_none() {
            return Ok(None);
        }
    }
    let board = BoardState::setup(placements, first_player)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    Ok(Some(board))
}

fn choose_first_player() -> io::Result<Option<Player>> {
    loop {
        clear_screen();
        println!("Who takes the first turn? Enter w for White or b for Black; q to quit.");
        print!("> ");
        io::stdout().flush()?;
        let Some(input) = read_line()? else {
            return Ok(None);
        };
        match input.trim().to_ascii_lowercase().as_str() {
            "w" | "white" => return Ok(Some(Player::White)),
            "b" | "black" => return Ok(Some(Player::Black)),
            "q" => return Ok(None),
            _ => {}
        }
    }
}

fn read_line() -> io::Result<Option<String>> {
    let mut input = String::new();
    if io::stdin().read_line(&mut input)? == 0 {
        Ok(None)
    } else {
        Ok(Some(input))
    }
}

fn parse_position(input: &str) -> Option<Position> {
    let mut values = input.split_whitespace();
    let row = values.next()?.parse::<u8>().ok()?;
    let col = values.next()?.parse::<u8>().ok()?;
    if values.next().is_some() {
        return None;
    }
    Position::new(row, col)
}

fn parse_move(input: &str) -> Option<(Position, Position)> {
    let mut values = input.split_whitespace();
    let from_row = values.next()?.parse::<u8>().ok()?;
    let from_col = values.next()?.parse::<u8>().ok()?;
    let to_row = values.next()?.parse::<u8>().ok()?;
    let to_col = values.next()?.parse::<u8>().ok()?;
    if values.next().is_some() {
        return None;
    }
    Some((
        Position::new(from_row, from_col)?,
        Position::new(to_row, to_col)?,
    ))
}

fn clear_screen() {
    print!("\x1b[2J\x1b[3J\x1b[H");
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
#[cfg(test)]
fn demo_armies() -> Vec<PlacedPiece> {
    let mut pieces = Vec::new();
    for (side, owner) in [(0, Player::White), (1, Player::Black)] {
        for (i, piece) in ROSTER.iter().enumerate() {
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

    #[test]
    fn coordinate_parsers_reject_partial_or_extra_input() {
        assert_eq!(parse_position("7 8"), Some(Position { row: 7, col: 8 }));
        assert_eq!(parse_position("7 8 9"), None);
        assert_eq!(parse_position("8 0"), None);
        assert_eq!(
            parse_move("0 0 0 1"),
            Some((Position { row: 0, col: 0 }, Position { row: 0, col: 1 }))
        );
        assert_eq!(parse_move("0 x 0 1"), None);
        assert_eq!(parse_move("0 0 0 1 extra"), None);
    }
}
