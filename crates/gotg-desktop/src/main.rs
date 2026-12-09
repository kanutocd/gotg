use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use gotg_client::{
    place_deployment_piece, randomize_deployment, ClientConfig, ClientSession, ClientStatus,
    DeploymentError, HotSeatSetup,
};
use gotg_protocol::{
    ChallengeResult, ClientCommand, MaskedPiece, Piece, Player, Position, ViewGameState, ROSTER,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    FirstTurn,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
    Finished,
}

struct GameApp {
    screen: Screen,
    setup: HotSeatSetup,
    session: Option<ClientSession>,
    selected: Option<Position>,
    notice: String,
    textures: BTreeMap<(Player, Piece), TextureHandle>,
}

impl GameApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut textures = BTreeMap::new();
        for owner in [Player::White, Player::Black] {
            for piece in ROSTER {
                if textures.contains_key(&(owner, piece)) {
                    continue;
                }
                let file = asset_name(piece, owner);
                let bytes = asset_bytes(file);
                if let Ok(image) = egui_extras::image::load_svg_bytes(bytes, &Default::default()) {
                    let texture =
                        cc.egui_ctx
                            .load_texture(file, image, egui::TextureOptions::LINEAR);
                    textures.insert((owner, piece), texture);
                }
            }
        }
        Self {
            screen: Screen::FirstTurn,
            setup: HotSeatSetup {
                first_player: ClientConfig::from_env().first_player,
                ..HotSeatSetup::default()
            },
            session: None,
            selected: None,
            notice: "Choose who moves first, then deploy your army.".into(),
            textures,
        }
    }

    fn start_game(&mut self) {
        let [white, black] = std::mem::replace(
            &mut self.setup.deployments,
            [Vec::with_capacity(21), Vec::with_capacity(21)],
        );
        match ClientSession::hot_seat(white, black, self.setup.first_player) {
            Ok(session) => {
                let player = session
                    .displayed_player()
                    .unwrap_or(self.setup.first_player);
                self.session = Some(session);
                self.screen = Screen::Handoff(player, false);
                self.notice = format!("Pass the device to {player:?} before revealing the board.");
            }
            Err(error) => self.notice = format!("Setup failed: {error}"),
        }
    }

    fn command(&mut self, command: ClientCommand) {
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
                self.screen = if session.status() == ClientStatus::Finished {
                    Screen::Finished
                } else {
                    Screen::Handoff(session.displayed_player().unwrap_or(Player::White), false)
                };
                if let Screen::Handoff(player, _) = self.screen {
                    self.notice =
                        format!("Pass the device to {player:?} before revealing the board.");
                }
            }
            Err(error) => self.notice = error.to_string(),
        }
    }

    fn board(
        &mut self,
        ui: &mut egui::Ui,
        pieces: &[(Position, Player, Option<Piece>)],
        cursor: Option<Position>,
    ) -> Option<Position> {
        let available = ui.available_size();
        let cell = (available.x.min(available.y * 9.0 / 8.0) / 9.0).clamp(36.0, 72.0);
        let board_size = Vec2::new(cell * 9.0, cell * 8.0);
        let (rect, _) = ui.allocate_exact_size(board_size, Sense::hover());
        let painter = ui.painter_at(rect);
        let mut clicked = None;
        for row_from_top in 0..8 {
            for col in 0..9 {
                let position = Position {
                    row: 7 - row_from_top,
                    col,
                };
                let cell_rect = Rect::from_min_size(
                    rect.min + Vec2::new(col as f32 * cell, row_from_top as f32 * cell),
                    Vec2::splat(cell),
                );
                let shade = if (position.row + col).is_multiple_of(2) {
                    Color32::from_rgb(203, 188, 158)
                } else {
                    Color32::from_rgb(151, 127, 93)
                };
                painter.rect_filled(cell_rect, 0.0, shade);
                painter.rect_stroke(
                    cell_rect,
                    0.0,
                    Stroke::new(1.0, Color32::from_rgb(74, 60, 43)),
                    egui::StrokeKind::Inside,
                );
                if cursor == Some(position) {
                    painter.rect_stroke(
                        cell_rect.shrink(2.0),
                        0.0,
                        Stroke::new(3.0, Color32::GOLD),
                        egui::StrokeKind::Inside,
                    );
                }
                if let Some((_, owner, rank)) = pieces.iter().find(|(at, _, _)| *at == position) {
                    if let Some(rank) = rank {
                        if let Some(texture) = self.textures.get(&(*owner, *rank)) {
                            painter.image(
                                texture.id(),
                                cell_rect.shrink(3.0),
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            painter.text(
                                cell_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                piece_short(*rank),
                                egui::FontId::proportional(12.0),
                                Color32::BLACK,
                            );
                        }
                    } else {
                        painter.text(
                            cell_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "···",
                            egui::FontId::proportional(16.0),
                            Color32::WHITE,
                        );
                    }
                }
                if ui
                    .interact(
                        cell_rect,
                        ui.scope_id().with((row_from_top, col)),
                        Sense::click(),
                    )
                    .clicked()
                {
                    clicked = Some(position);
                }
            }
        }
        clicked
    }
}

impl eframe::App for GameApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(38, 36, 32))
                    .inner_margin(20.0),
            )
            .show(root, |ui| {
                ui.heading(
                    egui::RichText::new("Game of the Generals")
                        .color(Color32::from_rgb(243, 226, 186)),
                );
                ui.add_space(14.0);
                match self.screen {
                    Screen::FirstTurn => {
                        ui.label("A private hot-seat match");
                        ui.horizontal(|ui| {
                            ui.label("First move");
                            egui::ComboBox::from_id_salt("first-player")
                                .selected_text(format!("{:?}", self.setup.first_player))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.setup.first_player,
                                        Player::White,
                                        "White",
                                    );
                                    ui.selectable_value(
                                        &mut self.setup.first_player,
                                        Player::Black,
                                        "Black",
                                    );
                                });
                        });
                        if ui.button("Begin White deployment").clicked() {
                            self.screen = Screen::Deploy(Player::White);
                        }
                    }
                    Screen::Deploy(player) => {
                        ui.horizontal_top(|ui| {
                            let army =
                                &self.setup.deployments[usize::from(player == Player::Black)];
                            let cells: Vec<_> = army
                                .iter()
                                .map(|item| (item.position, player, Some(item.piece)))
                                .collect();
                            if let Some(position) = self.board(ui, &cells, None) {
                                match place_deployment_piece(
                                    &mut self.setup.deployments,
                                    player,
                                    position,
                                ) {
                                    Err(DeploymentError::OutsideHome) => {
                                        self.notice =
                                            "Choose a square in your three home rows.".into()
                                    }
                                    Err(DeploymentError::Occupied) => {
                                        self.notice =
                                            "That square is occupied; choose an empty square."
                                                .into()
                                    }
                                    Err(DeploymentError::Complete) => {}
                                    Ok(piece) => {
                                        let placed = self.setup.deployments
                                            [usize::from(player == Player::Black)]
                                        .len();
                                        self.notice = format!("Placed {} of 21: {piece:?}", placed);
                                        if placed == ROSTER.len() {
                                            self.screen = Screen::Handoff(player.opponent(), true);
                                        }
                                    }
                                }
                            }
                            ui.add_space(20.0);
                            ui.vertical(|ui| {
                                ui.heading(format!("{player:?} deployment"));
                                ui.label("Your ranks remain hidden from the next player.");
                                if ui.button("Randomize remaining pieces").clicked() {
                                    randomize_deployment(&mut self.setup.deployments, player);
                                    self.screen = Screen::Handoff(player.opponent(), true);
                                }
                                ui.separator();
                                if let Some(piece) = ROSTER.get(
                                    self.setup.deployments[usize::from(player == Player::Black)]
                                        .len(),
                                ) {
                                    ui.label("Next piece");
                                    if let Some(texture) = self.textures.get(&(player, *piece)) {
                                        ui.image((texture.id(), Vec2::new(150.0, 100.0)));
                                    }
                                    ui.strong(format!("{piece:?}"));
                                }
                                ui.label(format!(
                                    "Placed: {}/21",
                                    self.setup.deployments[usize::from(player == Player::Black)]
                                        .len()
                                ));
                                ui.label(&self.notice);
                            });
                        });
                    }
                    Screen::Handoff(player, setup) => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(100.0);
                            ui.heading(format!("Pass to {player:?}"));
                            ui.label("The board is covered while the device changes hands.");
                            ui.add_space(20.0);
                            if ui.button("Ready — show my board").clicked() {
                                if setup && player == Player::Black {
                                    self.screen = Screen::Deploy(Player::Black);
                                } else if setup {
                                    self.start_game();
                                } else {
                                    self.screen = Screen::Playing;
                                }
                            }
                        });
                    }
                    Screen::Playing | Screen::Finished => {
                        if let Some(view) = self.session.as_ref().and_then(ClientSession::view) {
                            let pieces: Vec<_> = view
                                .pieces
                                .iter()
                                .map(|item| {
                                    (
                                        item.position,
                                        item.owner,
                                        match item.piece {
                                            MaskedPiece::Visible(rank) => Some(rank),
                                            MaskedPiece::Hidden { .. } => None,
                                        },
                                    )
                                })
                                .collect();
                            let viewer = view.viewer;
                            let state = view.state.clone();
                            ui.horizontal_top(|ui| {
                                if let Some(position) = self.board(ui, &pieces, self.selected) {
                                    match self.selected.take() {
                                        Some(from) => {
                                            self.command(ClientCommand::Move { from, to: position })
                                        }
                                        None => match &state {
                                            ViewGameState::InProgress { turn, .. }
                                                if *turn == viewer
                                                    && pieces.iter().any(
                                                        |(at, owner, rank)| {
                                                            *at == position
                                                                && *owner == viewer
                                                                && rank.is_some()
                                                        },
                                                    ) =>
                                            {
                                                self.selected = Some(position)
                                            }
                                            _ => {
                                                self.notice =
                                                    "Select one of your visible pieces first."
                                                        .into()
                                            }
                                        },
                                    }
                                }
                                ui.add_space(20.0);
                                ui.vertical(|ui| {
                                    ui.heading(format!("Your view: {viewer:?}"));
                                    match state {
                                        ViewGameState::InProgress { turn, pending_draw } => {
                                            ui.label(format!("{turn:?} to move"));
                                            if let Some(offerer) = pending_draw {
                                                ui.label(format!("{offerer:?} offered a draw."));
                                                ui.horizontal(|ui| {
                                                    if ui.button("Accept").clicked() {
                                                        self.command(ClientCommand::RespondDraw {
                                                            accept: true,
                                                        });
                                                    }
                                                    if ui.button("Decline").clicked() {
                                                        self.command(ClientCommand::RespondDraw {
                                                            accept: false,
                                                        });
                                                    }
                                                });
                                            } else if ui.button("Offer draw").clicked() {
                                                self.command(ClientCommand::OfferDraw);
                                            }
                                        }
                                        ViewGameState::Finished(reason) => {
                                            ui.heading("Game over");
                                            ui.label(format!("{reason:?}"));
                                        }
                                        ViewGameState::Setup => {
                                            ui.label("Waiting for setup");
                                        }
                                    }
                                    ui.separator();
                                    ui.label("Select a piece, then an adjacent square.");
                                    ui.label(&self.notice);
                                });
                            });
                        }
                    }
                }
            });
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "Game of the Generals",
        eframe::NativeOptions::default(),
        Box::new(|cc| Ok(Box::new(GameApp::new(cc)))),
    )
}

fn asset_name(piece: Piece, player: Player) -> &'static str {
    match piece {
        Piece::General5Star => {
            if player == Player::White {
                "GotG-001W.svg"
            } else {
                "GotG-001B.svg"
            }
        }
        Piece::General4Star => {
            if player == Player::White {
                "GotG-002W.svg"
            } else {
                "GotG-002B.svg"
            }
        }
        Piece::General3Star => {
            if player == Player::White {
                "GotG-003W.svg"
            } else {
                "GotG-003B.svg"
            }
        }
        Piece::General2Star => {
            if player == Player::White {
                "GotG-004W.svg"
            } else {
                "GotG-004B.svg"
            }
        }
        Piece::General1Star => {
            if player == Player::White {
                "GotG-005W.svg"
            } else {
                "GotG-005B.svg"
            }
        }
        Piece::Colonel => {
            if player == Player::White {
                "GotG-006W.svg"
            } else {
                "GotG-006B.svg"
            }
        }
        Piece::LtColonel => {
            if player == Player::White {
                "GotG-007W.svg"
            } else {
                "GotG-007B.svg"
            }
        }
        Piece::Major => {
            if player == Player::White {
                "GotG-008W.svg"
            } else {
                "GotG-008B.svg"
            }
        }
        Piece::Captain => {
            if player == Player::White {
                "GotG-009W.svg"
            } else {
                "GotG-009B.svg"
            }
        }
        Piece::FirstLieutenant => {
            if player == Player::White {
                "GotG-010W.svg"
            } else {
                "GotG-010B.svg"
            }
        }
        Piece::SecondLieutenant => {
            if player == Player::White {
                "GotG-011W.svg"
            } else {
                "GotG-011B.svg"
            }
        }
        Piece::Sergeant => {
            if player == Player::White {
                "GotG-012W.svg"
            } else {
                "GotG-012B.svg"
            }
        }
        Piece::Private => {
            if player == Player::White {
                "GotG-014W.svg"
            } else {
                "GotG-014B.svg"
            }
        }
        Piece::Flag => {
            if player == Player::White {
                "GotG-flagW.svg"
            } else {
                "GotG-flagB.svg"
            }
        }
        Piece::Spy => {
            if player == Player::White {
                "GotG-spyW.svg"
            } else {
                "GotG-spyB.svg"
            }
        }
    }
}

fn asset_bytes(file: &str) -> &'static [u8] {
    match file {
        "GotG-001W.svg" => include_bytes!("../../../assets/pieces/GotG-001W.svg"),
        "GotG-001B.svg" => include_bytes!("../../../assets/pieces/GotG-001B.svg"),
        "GotG-002W.svg" => include_bytes!("../../../assets/pieces/GotG-002W.svg"),
        "GotG-002B.svg" => include_bytes!("../../../assets/pieces/GotG-002B.svg"),
        "GotG-003W.svg" => include_bytes!("../../../assets/pieces/GotG-003W.svg"),
        "GotG-003B.svg" => include_bytes!("../../../assets/pieces/GotG-003B.svg"),
        "GotG-004W.svg" => include_bytes!("../../../assets/pieces/GotG-004W.svg"),
        "GotG-004B.svg" => include_bytes!("../../../assets/pieces/GotG-004B.svg"),
        "GotG-005W.svg" => include_bytes!("../../../assets/pieces/GotG-005W.svg"),
        "GotG-005B.svg" => include_bytes!("../../../assets/pieces/GotG-005B.svg"),
        "GotG-006B.svg" => include_bytes!("../../../assets/pieces/GotG-006B.svg"),
        _ => &[],
    }
}

fn piece_short(piece: Piece) -> &'static str {
    match piece {
        Piece::General5Star => "G5",
        Piece::General4Star => "G4",
        Piece::General3Star => "G3",
        Piece::General2Star => "G2",
        Piece::General1Star => "G1",
        Piece::Colonel => "COL",
        Piece::LtColonel => "LTC",
        Piece::Major => "MAJ",
        Piece::Captain => "CPT",
        Piece::FirstLieutenant => "1LT",
        Piece::SecondLieutenant => "2LT",
        Piece::Sergeant => "SGT",
        Piece::Private => "PVT",
        Piece::Spy => "SPY",
        Piece::Flag => "FLG",
    }
}
