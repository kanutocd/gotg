//! Shared, embedded GotG piece artwork for client applications.
//!
//! The SVG source files are packaged with this crate, so downstream clients
//! can embed them without reaching outside their published crate archive.

/// Returns the embedded SVG bytes for a canonical piece-art filename.
///
/// The accepted filenames are the SVGs listed in the repository's piece
/// artwork attribution file. Unknown names return `None`.
pub fn piece_svg(file_name: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match file_name {
        "GotG-001W.svg" => include_bytes!("../assets/pieces/GotG-001W.svg"),
        "GotG-001B.svg" => include_bytes!("../assets/pieces/GotG-001B.svg"),
        "GotG-002W.svg" => include_bytes!("../assets/pieces/GotG-002W.svg"),
        "GotG-002B.svg" => include_bytes!("../assets/pieces/GotG-002B.svg"),
        "GotG-003W.svg" => include_bytes!("../assets/pieces/GotG-003W.svg"),
        "GotG-003B.svg" => include_bytes!("../assets/pieces/GotG-003B.svg"),
        "GotG-004W.svg" => include_bytes!("../assets/pieces/GotG-004W.svg"),
        "GotG-004B.svg" => include_bytes!("../assets/pieces/GotG-004B.svg"),
        "GotG-005W.svg" => include_bytes!("../assets/pieces/GotG-005W.svg"),
        "GotG-005B.svg" => include_bytes!("../assets/pieces/GotG-005B.svg"),
        "GotG-006W.svg" => include_bytes!("../assets/pieces/GotG-006W.svg"),
        "GotG-006B.svg" => include_bytes!("../assets/pieces/GotG-006B.svg"),
        "GotG-007W.svg" => include_bytes!("../assets/pieces/GotG-007W.svg"),
        "GotG-007B.svg" => include_bytes!("../assets/pieces/GotG-007B.svg"),
        "GotG-008W.svg" => include_bytes!("../assets/pieces/GotG-008W.svg"),
        "GotG-008B.svg" => include_bytes!("../assets/pieces/GotG-008B.svg"),
        "GotG-009W.svg" => include_bytes!("../assets/pieces/GotG-009W.svg"),
        "GotG-009B.svg" => include_bytes!("../assets/pieces/GotG-009B.svg"),
        "GotG-010W.svg" => include_bytes!("../assets/pieces/GotG-010W.svg"),
        "GotG-010B.svg" => include_bytes!("../assets/pieces/GotG-010B.svg"),
        "GotG-011W.svg" => include_bytes!("../assets/pieces/GotG-011W.svg"),
        "GotG-011B.svg" => include_bytes!("../assets/pieces/GotG-011B.svg"),
        "GotG-012W.svg" => include_bytes!("../assets/pieces/GotG-012W.svg"),
        "GotG-012B.svg" => include_bytes!("../assets/pieces/GotG-012B.svg"),
        "GotG-014W.svg" => include_bytes!("../assets/pieces/GotG-014W.svg"),
        "GotG-014B.svg" => include_bytes!("../assets/pieces/GotG-014B.svg"),
        "GotG-flagW.svg" => include_bytes!("../assets/pieces/GotG-flagW.svg"),
        "GotG-flagB.svg" => include_bytes!("../assets/pieces/GotG-flagB.svg"),
        "GotG-spyW.svg" => include_bytes!("../assets/pieces/GotG-spyW.svg"),
        "GotG-spyB.svg" => include_bytes!("../assets/pieces/GotG-spyB.svg"),
        _ => return None,
    };
    Some(bytes)
}

/// Returns the simplified, board-sized artwork for a canonical piece-art filename.
///
/// Accepts the same names as [`piece_svg`]. Labels are paths, so no fonts are needed.
pub fn board_piece_svg(file_name: &str) -> Option<&'static [u8]> {
    let bytes: &'static [u8] = match file_name {
        "GotG-001W.svg" => include_bytes!("../assets/board/GotG-001W.svg"),
        "GotG-001B.svg" => include_bytes!("../assets/board/GotG-001B.svg"),
        "GotG-002W.svg" => include_bytes!("../assets/board/GotG-002W.svg"),
        "GotG-002B.svg" => include_bytes!("../assets/board/GotG-002B.svg"),
        "GotG-003W.svg" => include_bytes!("../assets/board/GotG-003W.svg"),
        "GotG-003B.svg" => include_bytes!("../assets/board/GotG-003B.svg"),
        "GotG-004W.svg" => include_bytes!("../assets/board/GotG-004W.svg"),
        "GotG-004B.svg" => include_bytes!("../assets/board/GotG-004B.svg"),
        "GotG-005W.svg" => include_bytes!("../assets/board/GotG-005W.svg"),
        "GotG-005B.svg" => include_bytes!("../assets/board/GotG-005B.svg"),
        "GotG-006W.svg" => include_bytes!("../assets/board/GotG-006W.svg"),
        "GotG-006B.svg" => include_bytes!("../assets/board/GotG-006B.svg"),
        "GotG-007W.svg" => include_bytes!("../assets/board/GotG-007W.svg"),
        "GotG-007B.svg" => include_bytes!("../assets/board/GotG-007B.svg"),
        "GotG-008W.svg" => include_bytes!("../assets/board/GotG-008W.svg"),
        "GotG-008B.svg" => include_bytes!("../assets/board/GotG-008B.svg"),
        "GotG-009W.svg" => include_bytes!("../assets/board/GotG-009W.svg"),
        "GotG-009B.svg" => include_bytes!("../assets/board/GotG-009B.svg"),
        "GotG-010W.svg" => include_bytes!("../assets/board/GotG-010W.svg"),
        "GotG-010B.svg" => include_bytes!("../assets/board/GotG-010B.svg"),
        "GotG-011W.svg" => include_bytes!("../assets/board/GotG-011W.svg"),
        "GotG-011B.svg" => include_bytes!("../assets/board/GotG-011B.svg"),
        "GotG-012W.svg" => include_bytes!("../assets/board/GotG-012W.svg"),
        "GotG-012B.svg" => include_bytes!("../assets/board/GotG-012B.svg"),
        "GotG-014W.svg" => include_bytes!("../assets/board/GotG-014W.svg"),
        "GotG-014B.svg" => include_bytes!("../assets/board/GotG-014B.svg"),
        "GotG-flagW.svg" => include_bytes!("../assets/board/GotG-flagW.svg"),
        "GotG-flagB.svg" => include_bytes!("../assets/board/GotG-flagB.svg"),
        "GotG-spyW.svg" => include_bytes!("../assets/board/GotG-spyW.svg"),
        "GotG-spyB.svg" => include_bytes!("../assets/board/GotG-spyB.svg"),
        _ => return None,
    };
    Some(bytes)
}

#[cfg(test)]
mod board_tests {
    use super::*;

    #[test]
    fn every_piece_has_font_free_board_art() {
        let codes = [
            "001", "002", "003", "004", "005", "006", "007", "008", "009", "010", "011", "012",
            "014", "spy", "flag",
        ];
        for code in codes {
            for side in ["W", "B"] {
                let name = format!("GotG-{code}{side}.svg");
                assert!(piece_svg(&name).is_some(), "{name}");
                let board = std::str::from_utf8(board_piece_svg(&name).unwrap()).unwrap();
                assert!(!board.contains("<text"), "{name}");
            }
        }
    }
}
