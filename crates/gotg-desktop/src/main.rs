use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use gotg_assets::piece_svg;
use gotg_client::{
    is_legal_move_destination, place_deployment_piece, randomize_deployment, ClientConfig,
    ClientSession, ClientStartupMode, ClientStatus, DeploymentError, HotSeatSetup,
    NetworkConnection,
};
use gotg_core::{GameAction, PieceId, PlacedPiece};
use gotg_intelligence::{
    AutoplayMatch, CandidateBudget, DemoDisplayFrame, DeploymentCandidate, IntelligenceLevel,
    ManualPlacement, PracticeMatch, PracticePolicy,
};
use gotg_protocol::{
    ChallengeResult, ClientCommand, MaskedPiece, Piece, Player, Position, ServerEvent,
    ViewGameState, ROSTER,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    FirstTurn,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
    Finished,
    Waiting,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LocalMode {
    HotSeat,
    Practice(Player),
    Demo,
}

struct GameApp {
    screen: Screen,
    setup: HotSeatSetup,
    session: Option<ClientSession>,
    selected: Option<Position>,
    drag_from: Option<Position>,
    confirm_resignation: bool,
    notice: String,
    textures: BTreeMap<(Player, Piece), TextureHandle>,
    config: ClientConfig,
    room_code_input: String,
    network: Option<NetworkConnection>,
    startup_pending: bool,
    local_mode: LocalMode,
    smart_candidate: Option<DeploymentCandidate>,
    smart_ordinal: u64,
    smart_budget: usize,
    intelligence_level: IntelligenceLevel,
    local_practice: Option<PracticeMatch>,
    autoplay: Option<AutoplayMatch>,
    autoplay_running: bool,
    autoplay_steps: usize,
    autoplay_notice: String,
}

impl GameApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = ClientConfig::from_env();
        let mut textures = BTreeMap::new();
        for owner in [Player::White, Player::Black] {
            for piece in ROSTER {
                if textures.contains_key(&(owner, piece)) {
                    continue;
                }
                let file = asset_name(piece, owner);
                let bytes = piece_svg(file).unwrap_or(&[]);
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
                first_player: config.first_player,
                ..HotSeatSetup::default()
            },
            session: None,
            selected: None,
            drag_from: None,
            confirm_resignation: false,
            notice: "Choose who moves first, then deploy your army.".into(),
            textures,
            room_code_input: config.room_code.clone().unwrap_or_default(),
            startup_pending: config.startup_mode != ClientStartupMode::Interactive,
            config,
            network: None,
            local_mode: LocalMode::HotSeat,
            smart_candidate: None,
            smart_ordinal: 0,
            smart_budget: 32,
            intelligence_level: IntelligenceLevel::Practice,
            local_practice: None,
            autoplay: None,
            autoplay_running: false,
            autoplay_steps: 0,
            autoplay_notice: String::new(),
        }
    }

    fn connect_room(&mut self, room_code: Option<&str>) {
        match NetworkConnection::open(&self.config.server_url, room_code, self.setup.first_player) {
            Ok(network) => {
                let player = network.credentials.player;
                self.room_code_input = network.credentials.room_code.clone();
                self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
                self.session = Some(ClientSession::network(player));
                self.screen = Screen::Deploy(player);
                self.notice = format!(
                    "Room {} as {player:?}. Deploy privately.",
                    network.credentials.room_code
                );
                self.network = Some(network);
            }
            Err(error) => self.notice = error,
        }
    }

    fn finish_deployment(&mut self, player: Player) {
        if let Some(network) = &self.network {
            let command = ClientCommand::Deploy {
                pieces: self.setup.deployments[usize::from(player == Player::Black)].clone(),
            };
            let message = gotg_protocol::ClientMessage {
                version: gotg_protocol::PROTOCOL_VERSION,
                command,
            };
            if network.commands.send(message).is_ok() {
                self.screen = Screen::Waiting;
                self.notice =
                    format!("Deployment sent for {player:?}; waiting for the other player.");
            } else {
                self.notice = "Network connection closed before deployment was sent.".into();
            }
        } else if let LocalMode::Practice(human) = self.local_mode {
            let agent = human.opponent();
            let candidate = PracticePolicy::with_level(
                0xA17E,
                CandidateBudget::default(),
                self.intelligence_level,
            )
            .deployment_candidate(agent, &[], 0);
            match candidate {
                Ok(candidate) => {
                    let white = if human == Player::White {
                        deployment_with_ids(human, &self.setup.deployments[0])
                    } else {
                        deployment_with_ids(Player::White, &candidate_deployment(&candidate))
                    };
                    let black = if human == Player::Black {
                        deployment_with_ids(human, &self.setup.deployments[1])
                    } else {
                        deployment_with_ids(Player::Black, &candidate_deployment(&candidate))
                    };
                    match PracticeMatch::new_with_level(
                        white,
                        black,
                        self.setup.first_player,
                        human,
                        0xA17E,
                        CandidateBudget::default(),
                        self.intelligence_level,
                    ) {
                        Ok(mut game) => {
                            let initial_agent_error = game.agent_turn().err();
                            self.local_practice = Some(game);
                            self.screen = Screen::Playing;
                            self.notice = initial_agent_error.map_or_else(
                                || "Local practice match started.".into(),
                                |error| format!("Practice agent stopped: {error}"),
                            );
                        }
                        Err(error) => {
                            self.notice = format!("Could not start practice match: {error}")
                        }
                    }
                }
                Err(error) => self.notice = format!("Agent deployment failed: {error}"),
            }
        } else {
            self.screen = Screen::Handoff(player.opponent(), true);
        }
    }

    fn preview_smart_deployment(&mut self, player: Player) {
        let army = &self.setup.deployments[usize::from(player == Player::Black)];
        let manual: Vec<_> = army
            .iter()
            .map(|piece| ManualPlacement {
                piece: piece.piece,
                position: piece.position,
            })
            .collect();
        let Some(budget) = CandidateBudget::new(self.smart_budget) else {
            self.notice = "Choose a valid smartness budget.".into();
            return;
        };
        let seed = 0x51A1;
        match PracticePolicy::with_level(seed, budget, self.intelligence_level)
            .deployment_candidate(player, &manual, self.smart_ordinal)
        {
            Ok(candidate) => {
                self.smart_candidate = Some(candidate);
                self.notice = format!(
                    "Smart deployment preview {}. Review it, accept it, or ask for another.",
                    self.smart_ordinal + 1
                );
            }
            Err(error) => self.notice = format!("Could not generate deployment: {error}"),
        }
    }

    fn reroll_smart_deployment(&mut self, player: Player) {
        self.smart_ordinal = self.smart_ordinal.wrapping_add(1);
        self.preview_smart_deployment(player);
    }

    fn accept_smart_deployment(&mut self, player: Player) {
        let Some(candidate) = self.smart_candidate.take() else {
            return;
        };
        self.setup.deployments[usize::from(player == Player::Black)] =
            candidate_deployment(&candidate);
        self.finish_deployment(player);
    }

    fn start_autoplay(&mut self) {
        let white_candidate =
            PracticePolicy::with_level(101, CandidateBudget::default(), self.intelligence_level)
                .deployment_candidate(Player::White, &[], 0);
        let black_candidate =
            PracticePolicy::with_level(202, CandidateBudget::default(), self.intelligence_level)
                .deployment_candidate(Player::Black, &[], 0);
        let (Ok(white), Ok(black)) = (white_candidate, black_candidate) else {
            self.notice = "Could not generate demo formations.".into();
            return;
        };
        let game = AutoplayMatch::new_with_levels(
            deployment_with_ids(Player::White, &candidate_deployment(&white)),
            deployment_with_ids(Player::Black, &candidate_deployment(&black)),
            self.setup.first_player,
            101,
            202,
            CandidateBudget::default(),
            [self.intelligence_level, self.intelligence_level],
        );
        match game {
            Ok(game) => {
                self.autoplay = Some(game);
                self.autoplay_running = false;
                self.autoplay_steps = 0;
                self.local_mode = LocalMode::Demo;
                self.screen = Screen::Playing;
                self.notice = "Agent demo ready. Step once or start autoplay.".into();
            }
            Err(error) => self.notice = format!("Could not start demo: {error}"),
        }
    }

    fn autoplay_step(&mut self) {
        if self.autoplay_steps >= 500 {
            self.autoplay_running = false;
            self.autoplay_notice =
                "Demo paused at the 500-step presentation limit; this is not a game result.".into();
            return;
        }
        let result = self.autoplay.as_mut().map(AutoplayMatch::step);
        match result {
            Some(Ok(step)) => {
                self.autoplay_steps += 1;
                self.autoplay_notice = format!("Step {}: {:#?}", self.autoplay_steps, step.actor);
                if matches!(step.frame.state, ViewGameState::Finished(_)) {
                    self.autoplay_running = false;
                }
            }
            Some(Err(gotg_intelligence::MatchError::Finished)) => {
                self.autoplay_running = false;
                self.autoplay_notice = "Demo finished.".into();
            }
            Some(Err(error)) => {
                self.autoplay_running = false;
                self.autoplay_notice = format!("Demo stopped: {error}");
            }
            None => {}
        }
    }

    fn poll_network(&mut self) {
        let messages: Vec<_> = self
            .network
            .as_ref()
            .map(|network| network.events.try_iter().collect())
            .unwrap_or_default();
        for message in messages {
            let deployment_required = matches!(&message.event, ServerEvent::DeploymentRequired);
            let Some(session) = self.session.as_mut() else {
                continue;
            };
            if let Err(error) = session.receive(message) {
                self.notice = error.to_string();
                continue;
            }
            match session.status() {
                ClientStatus::InProgress => self.screen = Screen::Playing,
                ClientStatus::Finished => self.screen = Screen::Finished,
                ClientStatus::WaitingForOpponent | ClientStatus::SetupAccepted => {
                    self.screen = Screen::Waiting
                }
                ClientStatus::Failed => {
                    self.notice = session.last_error().unwrap_or("Network error").to_owned()
                }
                _ => {}
            }
            if let Some((result, _)) = session.last_challenge() {
                self.notice = format!("Challenge: {result:?}");
            }
            if deployment_required {
                if let Some(network) = &self.network {
                    let player = network.credentials.player;
                    let pieces =
                        self.setup.deployments[usize::from(player == Player::Black)].clone();
                    if pieces.len() == ROSTER.len() {
                        let message = gotg_protocol::ClientMessage {
                            version: gotg_protocol::PROTOCOL_VERSION,
                            command: ClientCommand::Deploy { pieces },
                        };
                        match network.send(message) {
                            Ok(()) => self.notice = "Deployment restored after reconnect.".into(),
                            Err(error) => {
                                self.notice = format!("Could not resubmit deployment: {error}")
                            }
                        }
                    }
                }
            }
        }
        let statuses: Vec<_> = self
            .network
            .as_ref()
            .map(|network| network.statuses.try_iter().collect())
            .unwrap_or_default();
        for status in statuses {
            self.notice = match status {
                gotg_client::NetworkStatus::Connecting => "Connecting to the game server…".into(),
                gotg_client::NetworkStatus::Connected => {
                    "Connected to the game server; current view received.".into()
                }
                gotg_client::NetworkStatus::Reconnecting => {
                    "Connection lost. Reconnecting; gameplay is paused.".into()
                }
                gotg_client::NetworkStatus::Disconnected => {
                    "Connection worker stopped. Restart the client to rejoin this room.".into()
                }
            };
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
        if let Some(game) = self.local_practice.as_mut() {
            let action = match command {
                ClientCommand::Move { from, to } => GameAction::Move {
                    player: game.human_view().viewer,
                    from,
                    to,
                },
                ClientCommand::OfferDraw => GameAction::OfferDraw {
                    player: game.human_view().viewer,
                },
                ClientCommand::RespondDraw { accept } => GameAction::RespondDraw {
                    player: game.human_view().viewer,
                    accept,
                },
                ClientCommand::Resign => GameAction::Resign {
                    player: game.human_view().viewer,
                },
                ClientCommand::Deploy { .. } => return,
            };
            match game.human_action(action) {
                Ok(transition) => {
                    self.notice = transition.challenge.map_or_else(
                        || "Action accepted.".into(),
                        |result| format!("Challenge: {result:?}"),
                    );
                    match game.agent_turn() {
                        Ok(Some(agent_transition)) => {
                            self.notice = agent_transition.challenge.map_or_else(
                                || "Agent moved.".into(),
                                |result| format!("Agent challenge: {result:?}"),
                            );
                        }
                        Ok(None) => {}
                        Err(error) => self.notice = format!("Agent stopped: {error}"),
                    }
                    if matches!(game.human_view().state, ViewGameState::Finished(_)) {
                        self.screen = Screen::Finished;
                    }
                }
                Err(error) => self.notice = error.to_string(),
            }
            return;
        }
        if self
            .network
            .as_ref()
            .is_some_and(|network| !network.is_connected())
        {
            self.notice = "Waiting for the server connection and current view.".into();
            return;
        }
        let result = match self.session.as_mut() {
            Some(session) => session.dispatch(command),
            None => return,
        };
        match result {
            Ok(outcome) => {
                if let Some(message) = outcome.outgoing {
                    if let Some(network) = &self.network {
                        match network.send(message) {
                            Ok(()) => self.notice = "Command sent; awaiting server.".into(),
                            Err(error) => self.notice = error,
                        }
                    }
                    return;
                }
                self.notice = match outcome.challenge {
                    Some(ChallengeResult::AttackerWins) => "Challenge: attacker wins.".into(),
                    Some(ChallengeResult::DefenderWins) => "Challenge: defender wins.".into(),
                    Some(ChallengeResult::BothEliminated) => {
                        "Challenge: both pieces are eliminated.".into()
                    }
                    None => "Action accepted.".into(),
                };
                let Some(session) = self.session.as_ref() else {
                    return;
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
        view: Option<&gotg_protocol::PlayerView>,
    ) -> (Option<Position>, Option<(Position, Position)>) {
        let available = ui.available_size();
        let cell = (available.x.min(available.y * 9.0 / 8.0) / 9.0).clamp(36.0, 72.0);
        let board_size = Vec2::new(cell * 9.0, cell * 8.0);
        let (rect, _) = ui.allocate_exact_size(board_size, Sense::hover());
        let painter = ui.painter_at(rect);
        let mut clicked = None;
        let mut dropped = None;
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
                if self.drag_from == Some(position) {
                    painter.rect_stroke(
                        cell_rect.shrink(2.0),
                        0.0,
                        Stroke::new(4.0, Color32::GOLD),
                        egui::StrokeKind::Inside,
                    );
                }
                let dragging = self.drag_from;
                let legal_target = dragging.is_some_and(|from| {
                    view.is_some_and(|view| is_legal_move_destination(view, from, position))
                });
                if legal_target {
                    painter.rect_filled(
                        cell_rect.shrink(5.0),
                        3.0,
                        Color32::from_rgba_unmultiplied(60, 190, 90, 100),
                    );
                    painter.rect_stroke(
                        cell_rect.shrink(3.0),
                        3.0,
                        Stroke::new(3.0, Color32::LIGHT_GREEN),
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
                        painter.circle_filled(
                            cell_rect.center(),
                            (cell * 0.29).min(18.0),
                            if *owner == Player::White {
                                Color32::from_rgb(238, 232, 218)
                            } else {
                                Color32::from_rgb(48, 47, 44)
                            },
                        );
                        painter.text(
                            cell_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "···",
                            egui::FontId::proportional(16.0),
                            Color32::WHITE,
                        );
                    }
                }
                let response = ui.interact(
                    cell_rect,
                    ui.scope_id().with((row_from_top, col)),
                    Sense::click_and_drag(),
                );
                let draggable = view.is_some_and(|view| {
                    pieces.iter().any(|(at, owner, rank)| {
                        *at == position && *owner == view.viewer && rank.is_some()
                    }) && matches!(&view.state, ViewGameState::InProgress { turn, .. } if *turn == view.viewer)
                });
                let pointer_over_cell = ui.input(|input| {
                    input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pointer| cell_rect.contains(pointer))
                });
                let pointer_down = ui.input(|input| input.pointer.primary_down());
                if legal_target && dragging.is_some() && pointer_over_cell && pointer_down {
                    painter.rect_filled(
                        cell_rect.shrink(5.0),
                        3.0,
                        Color32::from_rgba_unmultiplied(35, 145, 225, 125),
                    );
                    painter.rect_stroke(
                        cell_rect.shrink(3.0),
                        3.0,
                        Stroke::new(3.0, Color32::LIGHT_BLUE),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.hovered() || pointer_over_cell {
                    let cursor = if self.drag_from.is_some() && pointer_down {
                        egui::CursorIcon::Grabbing
                    } else if draggable {
                        egui::CursorIcon::Grab
                    } else {
                        egui::CursorIcon::Default
                    };
                    ui.ctx().set_cursor_icon(cursor);
                }
                if response.drag_started() && draggable {
                    self.drag_from = Some(position);
                }
                if response.clicked() {
                    clicked = Some(position);
                }
                if response.drag_stopped() {
                    if let (Some(from), Some(pointer)) = (
                        self.drag_from,
                        ui.input(|input| input.pointer.interact_pos()),
                    ) {
                        let col = ((pointer.x - rect.min.x) / cell).floor() as i32;
                        let row_from_top = ((pointer.y - rect.min.y) / cell).floor() as i32;
                        if (0..9).contains(&col) && (0..8).contains(&row_from_top) {
                            let to = Position {
                                row: (7 - row_from_top) as u8,
                                col: col as u8,
                            };
                            if view.is_some_and(|view| is_legal_move_destination(view, from, to)) {
                                dropped = Some((from, to));
                            }
                        }
                    }
                    self.drag_from = None;
                }
            }
        }
        (clicked, dropped)
    }
}

impl eframe::App for GameApp {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_network();
        if self.autoplay_running {
            self.autoplay_step();
            root.ctx()
                .request_repaint_after(std::time::Duration::from_millis(450));
        }
        if self.startup_pending {
            self.startup_pending = false;
            match self.config.startup_mode {
                ClientStartupMode::CreateRoom => self.connect_room(None),
                ClientStartupMode::JoinRoom => {
                    let room = self.config.room_code.clone();
                    if let Some(room) = room {
                        self.connect_room(Some(&room));
                    } else {
                        self.notice = "Join mode requires GOTG_ROOM_CODE.".into();
                    }
                }
                ClientStartupMode::Interactive => {}
            }
        }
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
                        ui.label("Choose local hot-seat or a server-hosted match.");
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
                        if ui.button("Begin local hot-seat").clicked() {
                            self.local_mode = LocalMode::HotSeat;
                            self.screen = Screen::Deploy(Player::White);
                        }
                        ui.horizontal(|ui| {
                            ui.label("Practice as");
                            let mut human = match self.local_mode {
                                LocalMode::Practice(player) => player,
                                _ => Player::White,
                            };
                            egui::ComboBox::from_id_salt("practice-side")
                                .selected_text(format!("{human:?}"))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut human, Player::White, "White");
                                    ui.selectable_value(&mut human, Player::Black, "Black");
                                });
                            if ui.button("Play against Practice intelligence").clicked() {
                                self.local_mode = LocalMode::Practice(human);
                                self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
                                self.smart_candidate = None;
                                self.screen = Screen::Deploy(human);
                            }
                        });
                        if ui.button("Watch two agents play").clicked() {
                            self.start_autoplay();
                        }
                        ui.separator();
                        ui.label("Network match");
                        ui.horizontal(|ui| {
                            ui.label("Server");
                            ui.text_edit_singleline(&mut self.config.server_url);
                        });
                        if ui.button("Create room").clicked() {
                            self.connect_room(None);
                        }
                        ui.horizontal(|ui| {
                            ui.label("Room code");
                            ui.text_edit_singleline(&mut self.room_code_input);
                            if ui.button("Join room").clicked() {
                                let room = self.room_code_input.trim().to_owned();
                                if room.is_empty() {
                                    self.notice = "Enter a room code to join.".into();
                                } else {
                                    self.connect_room(Some(&room));
                                }
                            }
                        });
                        ui.label(&self.notice);
                    }
                    Screen::Deploy(player) => {
                        ui.horizontal_top(|ui| {
                            let player_index = usize::from(player == Player::Black);
                            let displayed_army = self.smart_candidate.as_ref().map_or_else(
                                || self.setup.deployments[player_index].clone(),
                                candidate_deployment,
                            );
                            let cells: Vec<_> = displayed_army.iter().map(|item| (item.position, player, Some(item.piece))).collect();
                            if let Some(position) = self.board(ui, &cells, None, None).0 {
                                if self.smart_candidate.is_some() {
                                    self.notice = "Accept or reroll this preview before editing the manual setup.".into();
                                } else {
                                    match place_deployment_piece(&mut self.setup.deployments, player, position) {
                                        Err(DeploymentError::OutsideHome) => self.notice = "Choose a square in your three home rows.".into(),
                                        Err(DeploymentError::Occupied) => self.notice = "That square is occupied; choose an empty square.".into(),
                                        Err(DeploymentError::Complete) => {}
                                        Ok(piece) => {
                                            let placed = self.setup.deployments[player_index].len();
                                            self.notice = format!("Placed {} of 21: {piece:?}", placed);
                                            if placed == ROSTER.len() && !matches!(self.local_mode, LocalMode::Practice(_)) {
                                                self.finish_deployment(player);
                                            }
                                        }
                                    }
                                }
                            }
                            ui.add_space(20.0);
                            ui.vertical(|ui| {
                                ui.heading(format!("{player:?} deployment"));
                                ui.label("Your ranks remain hidden from the next player.");
                                if self.smart_candidate.is_none() {
                                    if ui.button("Randomize remaining pieces").clicked() {
                                    randomize_deployment(&mut self.setup.deployments, player);
                                    self.finish_deployment(player);
                                    }
                                    ui.separator();
                                    ui.label("Intelligence level");
                                    egui::ComboBox::from_id_salt("intelligence-level")
                                        .selected_text(match self.intelligence_level {
                                            IntelligenceLevel::Practice => "Practice",
                                            IntelligenceLevel::Standard => "Standard",
                                            IntelligenceLevel::Strong => "Strong",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut self.intelligence_level,
                                                IntelligenceLevel::Practice,
                                                "Practice",
                                            );
                                            ui.selectable_value(
                                                &mut self.intelligence_level,
                                                IntelligenceLevel::Standard,
                                                "Standard",
                                            );
                                            ui.selectable_value(
                                                &mut self.intelligence_level,
                                                IntelligenceLevel::Strong,
                                                "Strong",
                                            );
                                        });
                                    ui.label("Candidate / recent history budget");
                                    egui::ComboBox::from_id_salt("smart-budget")
                                        .selected_text(match self.smart_budget {
                                            1 => "Quick",
                                            32 => "Balanced",
                                            _ => "Thorough",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(&mut self.smart_budget, 1, "Quick");
                                            ui.selectable_value(&mut self.smart_budget, 32, "Balanced");
                                            ui.selectable_value(&mut self.smart_budget, 128, "Thorough");
                                        });
                                    if ui.button("Preview smart deployment").clicked() {
                                        self.preview_smart_deployment(player);
                                    }
                                    if matches!(self.local_mode, LocalMode::Practice(_))
                                        && self.setup.deployments[player_index].len() == ROSTER.len()
                                        && ui.button("Use manual deployment").clicked()
                                    {
                                        self.finish_deployment(player);
                                    }
                                } else {
                                    ui.strong(format!("Preview candidate {}", self.smart_ordinal + 1));
                                    if ui.button("Accept deployment").clicked() {
                                        self.accept_smart_deployment(player);
                                    }
                                    if ui.button("Show another candidate").clicked() {
                                        self.reroll_smart_deployment(player);
                                    }
                                    if ui.button("Discard preview and keep editing").clicked() {
                                        self.smart_candidate = None;
                                    }
                                }
                                ui.separator();
                                if self.smart_candidate.is_none() {
                                    if let Some(piece) = ROSTER.get(self.setup.deployments[player_index].len()) {
                                        ui.label("Next piece");
                                        if let Some(texture) = self.textures.get(&(player, *piece)) {
                                            ui.image((texture.id(), Vec2::new(150.0, 100.0)));
                                        }
                                        ui.strong(format!("{piece:?}"));
                                    }
                                }
                                ui.label(format!(
                                    "Placed: {}/21",
                                    displayed_army.len()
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
                    Screen::Waiting => {
                        ui.vertical_centered(|ui| {
                            ui.add_space(100.0);
                            ui.heading("Waiting for the other player");
                            ui.label(format!("Room code: {}", self.room_code_input));
                            ui.label(&self.notice);
                        });
                    }
                    Screen::Playing | Screen::Finished => {
                        if matches!(self.local_mode, LocalMode::Demo) {
                            if let Some(frame) = self
                                .autoplay
                                .as_ref()
                                .map(AutoplayMatch::demo_display_frame)
                            {
                                draw_autoplay_frame(self, ui, frame);
                            }
                        } else if let Some(view) = self
                            .local_practice
                            .as_ref()
                            .map(PracticeMatch::human_view)
                            .or_else(|| self.session.as_ref().and_then(ClientSession::view).cloned())
                        {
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
                                let (clicked, dropped) =
                                    self.board(ui, &pieces, self.selected, Some(&view));
                                if let Some((from, to)) = dropped {
                                    self.selected = None;
                                    self.command(ClientCommand::Move { from, to });
                                }
                                if dropped.is_none() {
                                    if let Some(position) = clicked {
                                        match self.selected.take() {
                                            Some(from) => self.command(ClientCommand::Move {
                                                from,
                                                to: position,
                                            }),
                                            None => {
                                                match &state {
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
                                                    _ => self.notice =
                                                        "Select one of your visible pieces first."
                                                            .into(),
                                                }
                                            }
                                        }
                                    }
                                }
                                ui.add_space(20.0);
                                ui.vertical(|ui| {
                                    ui.heading(format!("Your view: {viewer:?}"));
                                    match state {
                                        ViewGameState::InProgress { turn, pending_draw } => {
                                            ui.label(format!("{turn:?} to move"));
                                            if self.local_practice.is_none() {
                                                if let Some(offerer) = pending_draw {
                                                    ui.label(format!("{offerer:?} offered a draw."));
                                                    ui.horizontal(|ui| {
                                                        if ui.button("Accept").clicked() {
                                                            self.command(ClientCommand::RespondDraw { accept: true });
                                                        }
                                                        if ui.button("Decline").clicked() {
                                                            self.command(ClientCommand::RespondDraw { accept: false });
                                                        }
                                                    });
                                                } else if ui.button("Offer draw").clicked() {
                                                    self.command(ClientCommand::OfferDraw);
                                                }
                                            } else {
                                                ui.label("Draw offers are unavailable in the Practice policy.");
                                            }
                                            if self.confirm_resignation {
                                                ui.label("Resign from this match?");
                                                ui.horizontal(|ui| {
                                                    if ui.button("Confirm resignation").clicked() {
                                                        self.confirm_resignation = false;
                                                        self.command(ClientCommand::Resign);
                                                    }
                                                    if ui.button("Keep playing").clicked() {
                                                        self.confirm_resignation = false;
                                                    }
                                                });
                                            } else if ui.button("Resign").clicked() {
                                                self.confirm_resignation = true;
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

fn candidate_deployment(candidate: &DeploymentCandidate) -> Vec<gotg_protocol::DeploymentPiece> {
    candidate
        .placements
        .iter()
        .map(|placement| gotg_protocol::DeploymentPiece {
            piece: placement.piece,
            position: placement.position,
        })
        .collect()
}

fn deployment_with_ids(
    player: Player,
    deployment: &[gotg_protocol::DeploymentPiece],
) -> Vec<PlacedPiece> {
    let start_id = if player == Player::White { 1 } else { 1001 };
    deployment
        .iter()
        .enumerate()
        .map(|(index, piece)| PlacedPiece {
            id: PieceId(start_id + index as u32),
            owner: player,
            piece: piece.piece,
            position: piece.position,
        })
        .collect()
}

fn draw_autoplay_frame(app: &mut GameApp, ui: &mut egui::Ui, frame: DemoDisplayFrame) {
    let pieces: Vec<_> = frame
        .pieces
        .iter()
        .map(|piece| (piece.position, piece.owner, Some(piece.rank)))
        .collect();
    ui.horizontal_top(|ui| {
        let _ = app.board(ui, &pieces, None, None);
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.heading("Intelligence demo");
            ui.label("Local demo: both armies' ranks are visible.");
            if let ViewGameState::InProgress { turn, .. } = frame.state {
                ui.label(format!("{turn:?} agent to move"));
            }
            ui.horizontal(|ui| {
                if app.autoplay_running {
                    if ui.button("Pause").clicked() {
                        app.autoplay_running = false;
                    }
                    ui.label("Step is available while paused.");
                } else if ui.button("Play").clicked() {
                    app.autoplay_running = true;
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(450));
                }
                if !app.autoplay_running && ui.button("Step").clicked() {
                    app.autoplay_step();
                }
                if ui.button("Stop demo").clicked() {
                    app.autoplay_running = false;
                    app.autoplay = None;
                    app.local_mode = LocalMode::HotSeat;
                    app.screen = Screen::FirstTurn;
                }
            });
            if let Some(transition) = frame.last_transition {
                if let Some(challenge) = transition.challenge {
                    ui.label(format!("Public challenge result: {challenge:?}"));
                }
                if let Some(result) = transition.game_over {
                    ui.heading(format!("Game over: {result:?}"));
                    app.autoplay_running = false;
                }
            }
            ui.label(format!("Steps: {} / 500", app.autoplay_steps));
            ui.label(&app.autoplay_notice);
        });
    });
}

fn main() -> eframe::Result {
    let viewport = app_icon()
        .map(|icon| egui::ViewportBuilder::default().with_icon(icon))
        .unwrap_or_default();
    eframe::run_native(
        "Game of the Generals",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(GameApp::new(cc)))),
    )
}

fn app_icon() -> Option<egui::IconData> {
    let mut rgba = vec![0; 64 * 64 * 4];
    let image = egui_extras::image::load_svg_bytes_with_size(
        piece_svg("GotG-001W.svg")?,
        egui::SizeHint::Size {
            width: 64,
            height: 64,
            maintain_aspect_ratio: true,
        },
        &Default::default(),
    )
    .ok()?;
    let size = image.resolution();
    let left = (64 - size[0]) / 2;
    let top = (64 - size[1]) / 2;
    for (index, pixel) in image.pixels().iter().enumerate() {
        let x = left + index % size[0];
        let y = top + index / size[0];
        let offset = (y * 64 + x) * 4;
        rgba[offset..offset + 4].copy_from_slice(&pixel.to_srgba_unmultiplied());
    }
    Some(egui::IconData {
        rgba,
        width: 64,
        height: 64,
    })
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
