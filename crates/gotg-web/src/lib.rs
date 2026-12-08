use gotg_client::{ClientSession, ClientStatus};
use gotg_protocol::{
    ChallengeResult, ClientCommand, DeploymentPiece, Piece, Player, Position, ViewGameState,
};
use wasm_bindgen::prelude::*;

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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    Setup,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
    Finished,
}

#[wasm_bindgen]
pub struct WebGame {
    screen: Screen,
    first_player: Player,
    deployments: [Vec<DeploymentPiece>; 2],
    session: Option<ClientSession>,
    notice: String,
}

#[wasm_bindgen]
impl WebGame {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            screen: Screen::Setup,
            first_player: Player::White,
            deployments: [Vec::with_capacity(21), Vec::with_capacity(21)],
            session: None,
            notice: "Choose a first player to begin.".into(),
        }
    }

    pub fn start(&mut self, first_player: &str) {
        self.first_player = if first_player.eq_ignore_ascii_case("black") {
            Player::Black
        } else {
            Player::White
        };
        self.screen = Screen::Deploy(Player::White);
        self.notice = "Deploy White's army in rows 0–2.".into();
    }

    pub fn deploy(&mut self, row: u8, col: u8) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment is not active.".into();
            return;
        };
        let Some(position) = Position::new(row, col) else {
            self.notice = "Choose a board square.".into();
            return;
        };
        let valid_home = match player {
            Player::White => row <= 2,
            Player::Black => row >= 5,
        };
        let army = &mut self.deployments[player_index(player)];
        if !valid_home {
            self.notice = format!("{player:?} can deploy only in their three home rows.");
        } else if army.iter().any(|piece| piece.position == position) {
            self.notice = "That square is occupied. Choose an empty home square.".into();
        } else if let Some(piece) = ROSTER.get(army.len()).copied() {
            army.push(DeploymentPiece { piece, position });
            self.notice = format!("Placed {} of 21: {piece:?}.", army.len());
            if army.len() == ROSTER.len() {
                self.screen = Screen::Handoff(player.opponent(), true);
                self.notice = format!(
                    "{player:?} deployment is hidden. Pass the device to {:?}.",
                    player.opponent()
                );
            }
        }
    }

    pub fn ready(&mut self) {
        match self.screen {
            Screen::Handoff(Player::Black, true) => {
                self.screen = Screen::Deploy(Player::Black);
                self.notice = "Deploy Black's army in rows 5–7.".into();
            }
            Screen::Handoff(_, true) => self.start_game(),
            Screen::Handoff(_, false) => {
                self.screen = Screen::Playing;
                self.notice = "Your turn. Select a piece, then its adjacent destination.".into();
            }
            _ => self.notice = "There is no handoff to confirm.".into(),
        }
    }

    pub fn move_piece(&mut self, from_row: u8, from_col: u8, to_row: u8, to_col: u8) {
        let (Some(from), Some(to)) = (
            Position::new(from_row, from_col),
            Position::new(to_row, to_col),
        ) else {
            self.notice = "Choose valid board coordinates.".into();
            return;
        };
        self.command(ClientCommand::Move { from, to });
    }

    pub fn offer_draw(&mut self) {
        self.command(ClientCommand::OfferDraw);
    }
    pub fn respond_draw(&mut self, accept: bool) {
        self.command(ClientCommand::RespondDraw { accept });
    }

    pub fn state_json(&self) -> String {
        let (phase, player, setup_handoff) = match self.screen {
            Screen::Setup => ("setup", "", false),
            Screen::Deploy(player) => ("deploy", player_name(player), false),
            Screen::Handoff(player, setup) => ("handoff", player_name(player), setup),
            Screen::Playing => ("playing", "", false),
            Screen::Finished => ("finished", "", false),
        };
        let placed = match self.screen {
            Screen::Deploy(player) => self.deployments[player_index(player)].len(),
            _ => 0,
        };
        let next_piece = match self.screen {
            Screen::Deploy(player) => ROSTER
                .get(self.deployments[player_index(player)].len())
                .map(|piece| format!("{piece:?}")),
            _ => None,
        };
        let deployment = match self.screen {
            Screen::Deploy(player) => {
                serde_json::to_string(&self.deployments[player_index(player)])
                    .unwrap_or_else(|_| "[]".into())
            }
            _ => "[]".into(),
        };
        let view = self
            .session
            .as_ref()
            .and_then(ClientSession::view)
            .and_then(|view| serde_json::to_string(view).ok())
            .unwrap_or_else(|| "null".into());
        format!(
            "{{\"phase\":{},\"player\":{},\"setup_handoff\":{},\"placed\":{},\"next_piece\":{},\"deployment\":{},\"notice\":{},\"view\":{}}}",
            json_string(phase), json_string(player), setup_handoff, placed,
            next_piece.map(|piece| json_string(&piece)).unwrap_or_else(|| "null".into()),
            deployment, json_string(&self.notice), view
        )
    }
}

impl WebGame {
    fn start_game(&mut self) {
        let [white, black] = std::mem::replace(
            &mut self.deployments,
            [Vec::with_capacity(21), Vec::with_capacity(21)],
        );
        match ClientSession::hot_seat(white, black, self.first_player) {
            Ok(session) => {
                let player = session.displayed_player().unwrap_or(self.first_player);
                self.session = Some(session);
                self.screen = Screen::Handoff(player, false);
                self.notice = format!("Pass the device to {player:?} before revealing the board.");
            }
            Err(error) => self.notice = format!("Setup failed: {error}"),
        }
    }

    fn command(&mut self, command: ClientCommand) {
        if self.screen != Screen::Playing {
            self.notice = "The game is not ready for that action.".into();
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match session.dispatch(command) {
            Ok(outcome) => {
                self.notice = match outcome.challenge {
                    Some(ChallengeResult::AttackerWins) => "Challenge: attacker wins.".into(),
                    Some(ChallengeResult::DefenderWins) => "Challenge: defender wins.".into(),
                    Some(ChallengeResult::BothEliminated) => {
                        "Challenge: both pieces are eliminated.".into()
                    }
                    None => "Action accepted.".into(),
                };
                if session.status() == ClientStatus::Finished {
                    self.screen = Screen::Finished;
                } else if let Some(player) = session.displayed_player() {
                    self.screen = Screen::Handoff(player, false);
                    self.notice =
                        format!("Pass the device to {player:?} before revealing the board.");
                }
                if let Some(view) = session.view() {
                    if matches!(view.state, ViewGameState::Finished(_)) {
                        self.screen = Screen::Finished;
                    }
                }
            }
            Err(error) => self.notice = error.to_string(),
        }
    }
}

impl Default for WebGame {
    fn default() -> Self {
        Self::new()
    }
}

fn player_index(player: Player) -> usize {
    usize::from(player == Player::Black)
}
fn player_name(player: Player) -> &'static str {
    if player == Player::White {
        "White"
    } else {
        "Black"
    }
}
fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gotg_protocol::MaskedPiece;

    #[test]
    fn deployment_flow_masks_opponent_ranks_in_serialized_state() {
        let mut game = WebGame::new();
        game.start("white");
        for row in 0..3 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.ready();
        for row in 5..8 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        assert!(matches!(game.screen, Screen::Handoff(Player::White, true)));
        game.ready();
        game.ready();
        assert!(matches!(game.screen, Screen::Playing));
        let state = game.state_json();
        let payload = serde_json::from_str::<serde_json::Value>(&state).expect("valid state");
        assert_eq!(payload["view"]["viewer"], "White");
        let hidden = payload["view"]["pieces"]
            .as_array()
            .expect("player view pieces")
            .iter()
            .filter(|piece| piece["owner"] == "Black")
            .all(|piece| piece["piece"]["visibility"] == "hidden");
        assert!(
            hidden,
            "opponent ranks must be redacted in the browser payload"
        );
        let view = game
            .session
            .as_ref()
            .and_then(ClientSession::view)
            .expect("player view");
        assert!(view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::Black)
            .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
    }
}
