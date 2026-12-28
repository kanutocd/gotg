use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, TextureHandle, Vec2};
use gotg_assets::{board_piece_svg, piece_svg};
use gotg_client::local_play::{
    self, AutoplaySession, CandidateBudget, DemoDisplayFrame, DemoSetup, IntelligenceLevel,
    MatchError, PracticeMatch, SmartDeploymentError, AUTOPLAY_STEP_LIMIT,
};
use gotg_client::{
    is_legal_move_destination, ClientConfig, ClientSession, ClientStartupMode, ClientStatus,
    DeploymentDraft, HotSeatSetup, NetworkConnection,
};
use gotg_core::GameAction;
use gotg_protocol::{
    ChallengeResult, ClientCommand, MaskedPiece, Piece, Player, Position, ServerEvent,
    ViewGameState, ROSTER,
};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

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

const AUTOPLAY_STEP_INTERVAL: Duration = Duration::from_millis(450);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum FinalizationEffect {
    SubmitNetwork,
    StartPractice(Player),
    Handoff(Player),
}

fn finalization_effect(networked: bool, mode: LocalMode, player: Player) -> FinalizationEffect {
    if networked {
        FinalizationEffect::SubmitNetwork
    } else if let LocalMode::Practice(human) = mode {
        FinalizationEffect::StartPractice(human)
    } else {
        FinalizationEffect::Handoff(player.opponent())
    }
}

fn should_restore_submitted_deployment(
    deployment_required: bool,
    deployment_was_submitted: bool,
    deployment_is_complete: bool,
) -> bool {
    deployment_required && deployment_was_submitted && deployment_is_complete
}

struct GameApp {
    screen: Screen,
    setup: HotSeatSetup,
    session: Option<ClientSession>,
    selected: Option<Position>,
    drag_from: Option<Position>,
    confirm_resignation: bool,
    pending_deployment_removal: Option<Position>,
    confirm_discard_deployment: bool,
    notice: String,
    /// Simplified art drawn on the board.
    textures: BTreeMap<(Player, Piece), TextureHandle>,
    /// Full art shown in the deployment preview.
    preview_textures: BTreeMap<(Player, Piece), TextureHandle>,
    config: ClientConfig,
    room_code_input: String,
    network: Option<NetworkConnection>,
    startup_pending: bool,
    local_mode: LocalMode,
    deployment_draft: Option<DeploymentDraft>,
    network_deployment_submitted: bool,
    smart_ordinal: u64,
    smart_budget: usize,
    intelligence_level: IntelligenceLevel,
    local_practice: Option<PracticeMatch>,
    autoplay: Option<AutoplaySession>,
    autoplay_running: bool,
    demo_setup: Option<DemoSetup>,
    autoplay_last_step: Option<Instant>,
    autoplay_notice: String,
}

impl GameApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = ClientConfig::from_env();
        // The full art has live <text> labels, which need system fonts.
        let mut svg_options = resvg::usvg::Options::default();
        svg_options.fontdb_mut().load_system_fonts();
        let load = |name: String, bytes: Option<&[u8]>| {
            let image = egui_extras::image::load_svg_bytes(bytes?, &svg_options).ok()?;
            Some(
                cc.egui_ctx
                    .load_texture(name, image, egui::TextureOptions::LINEAR),
            )
        };
        let mut textures = BTreeMap::new();
        let mut preview_textures = BTreeMap::new();
        for owner in [Player::White, Player::Black] {
            for piece in ROSTER {
                if textures.contains_key(&(owner, piece)) {
                    continue;
                }
                let file = asset_name(piece, owner);
                if let Some(texture) = load(format!("board/{file}"), board_piece_svg(file)) {
                    textures.insert((owner, piece), texture);
                }
                if let Some(texture) = load(format!("full/{file}"), piece_svg(file)) {
                    preview_textures.insert((owner, piece), texture);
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
            pending_deployment_removal: None,
            confirm_discard_deployment: false,
            notice: "Choose who moves first, then deploy your army.".into(),
            textures,
            preview_textures,
            room_code_input: config.room_code.clone().unwrap_or_default(),
            startup_pending: config.startup_mode != ClientStartupMode::Interactive,
            config,
            network: None,
            local_mode: LocalMode::HotSeat,
            deployment_draft: None,
            network_deployment_submitted: false,
            smart_ordinal: 0,
            smart_budget: 32,
            intelligence_level: IntelligenceLevel::Practice,
            local_practice: None,
            autoplay: None,
            autoplay_running: false,
            demo_setup: None,
            autoplay_last_step: None,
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
                self.network_deployment_submitted = false;
                self.begin_deployment(player);
                self.notice = format!(
                    "Room {} as {player:?}. Deploy privately.",
                    network.credentials.room_code
                );
                self.network = Some(network);
            }
            Err(error) => self.notice = error,
        }
    }

    fn begin_deployment(&mut self, player: Player) {
        let placements = self.setup.deployments[usize::from(player == Player::Black)].clone();
        match DeploymentDraft::from_placements(player, placements) {
            Ok(draft) => {
                self.deployment_draft = Some(draft);
                self.selected = None;
                self.drag_from = None;
                self.smart_ordinal = 0;
                self.screen = Screen::Deploy(player);
                self.notice =
                    "Edit your draft, fill remaining pieces, then finalize when ready.".into();
            }
            Err(error) => {
                self.deployment_draft = None;
                self.notice = format!("Could not open deployment draft: {error}");
            }
        }
    }

    fn sync_deployment_draft(&mut self) {
        if let Some(draft) = &self.deployment_draft {
            self.setup.deployments[usize::from(draft.player() == Player::Black)] =
                draft.pieces().to_vec();
        }
    }

    fn finalize_deployment(&mut self, player: Player) {
        let Some(draft) = self.deployment_draft.as_ref() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        if draft.player() != player {
            self.notice = "The active deployment belongs to the other player.".into();
            return;
        }
        let pieces = match draft.clone().finalize() {
            Ok(pieces) => pieces,
            Err(error) => {
                self.notice =
                    format!("Complete and validate the deployment before finalizing: {error}");
                return;
            }
        };
        self.setup.deployments[usize::from(player == Player::Black)] = pieces;
        match finalization_effect(self.network.is_some(), self.local_mode, player) {
            FinalizationEffect::SubmitNetwork => {
                if let Some(network) = &self.network {
                    let command = ClientCommand::Deploy {
                        pieces: self.setup.deployments[usize::from(player == Player::Black)]
                            .clone(),
                    };
                    let message = gotg_protocol::ClientMessage {
                        version: gotg_protocol::PROTOCOL_VERSION,
                        command,
                    };
                    if network.commands.send(message).is_ok() {
                        self.deployment_draft = None;
                        self.selected = None;
                        self.drag_from = None;
                        self.network_deployment_submitted = true;
                        self.screen = Screen::Waiting;
                        self.notice = format!(
                            "Deployment finalized for {player:?}; waiting for the other player."
                        );
                    } else {
                        self.network_deployment_submitted = false;
                        self.notice =
                            "Network connection closed before deployment was sent.".into();
                    }
                }
            }
            FinalizationEffect::StartPractice(human) => {
                self.start_practice_match(human);
            }
            FinalizationEffect::Handoff(next_player) => {
                self.deployment_draft = None;
                self.selected = None;
                self.drag_from = None;
                self.screen = Screen::Handoff(next_player, true);
                self.notice =
                    format!("{player:?} finalized deployment. Pass the device privately.");
            }
        }
    }

    fn start_practice_match(&mut self, human: Player) {
        let side = usize::from(human == Player::Black);
        match local_play::start_practice(
            human,
            &self.setup.deployments[side],
            self.setup.first_player,
            self.intelligence_level,
            CandidateBudget::default(),
        ) {
            Ok(mut game) => {
                let initial_agent_error = game.agent_turn().err();
                self.deployment_draft = None;
                self.selected = None;
                self.drag_from = None;
                self.local_practice = Some(game);
                self.screen = Screen::Playing;
                self.notice = initial_agent_error.map_or_else(
                    || "Local practice match started.".into(),
                    |error| format!("Practice agent stopped: {error}"),
                );
            }
            Err(local_play::LocalMatchError::Deployment { error, .. }) => {
                self.notice = format!("Agent deployment failed: {error}")
            }
            Err(error) => self.notice = format!("Could not start practice match: {error}"),
        }
    }

    fn deploy_smart_candidate(&mut self, player: Player) {
        let Some(draft) = self.deployment_draft.as_mut() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        if draft.player() != player {
            self.notice = "The active deployment belongs to the other player.".into();
            return;
        }
        let Some(budget) = CandidateBudget::new(self.smart_budget) else {
            self.notice = "Choose a valid smartness budget.".into();
            return;
        };
        match local_play::apply_smart_completion(
            draft,
            self.intelligence_level,
            budget,
            self.smart_ordinal,
        ) {
            Ok(_) => {
                self.selected = None;
                self.sync_deployment_draft();
                self.notice = format!(
                    "Smart deployment {} ({}) applied to the editable draft. You can adjust it, reroll, or finalize.",
                    self.smart_ordinal + 1,
                    local_play::smart_strategy(self.intelligence_level, self.smart_ordinal).name()
                );
            }
            Err(SmartDeploymentError::Generate(error)) => {
                self.notice = format!("Could not generate deployment: {error}")
            }
            Err(SmartDeploymentError::Apply(error)) => {
                self.notice = format!("Could not apply smart deployment: {error}")
            }
        }
    }

    fn reroll_smart_deployment(&mut self, player: Player) {
        self.smart_ordinal = self.smart_ordinal.wrapping_add(1);
        self.deploy_smart_candidate(player);
    }

    fn start_autoplay(&mut self) {
        let demo_setup = DemoSetup::new(
            self.setup.first_player,
            [101, 202],
            [self.intelligence_level; 2],
            CandidateBudget::default(),
        );
        match demo_setup.session() {
            Ok(game) => {
                self.autoplay = Some(game);
                self.demo_setup = Some(demo_setup);
                self.autoplay_running = false;
                self.autoplay_notice.clear();
                self.local_mode = LocalMode::Demo;
                self.screen = Screen::Playing;
                self.notice = "Choose both formations, then start the game.".into();
            }
            Err(local_play::LocalMatchError::Deployment { .. }) => {
                self.notice = "Could not generate demo formations.".into()
            }
            Err(error) => self.notice = format!("Could not start demo: {error}"),
        }
    }

    fn change_demo_candidate(&mut self, change: impl FnOnce(&mut DemoSetup)) {
        let Some(mut demo_setup) = self.demo_setup else {
            return;
        };
        change(&mut demo_setup);
        match demo_setup.session() {
            Ok(game) => {
                self.autoplay = Some(game);
                self.demo_setup = Some(demo_setup);
            }
            Err(error) => self.autoplay_notice = format!("Could not change the formation: {error}"),
        }
    }

    fn autoplay_step(&mut self) {
        if self.demo_setup.is_some() {
            return;
        }
        let Some(game) = self.autoplay.as_mut() else {
            return;
        };
        match game.step() {
            None => {
                self.autoplay_running = false;
                self.autoplay_notice = format!(
                    "Demo paused at the {AUTOPLAY_STEP_LIMIT}-step presentation limit; this is not a game result."
                );
            }
            Some(Ok(step)) => {
                self.autoplay_notice = format!("Step {}: {:#?}", game.steps(), step.actor);
                if matches!(step.frame.state, ViewGameState::Finished(_)) {
                    self.autoplay_running = false;
                }
            }
            Some(Err(MatchError::Finished)) => {
                self.autoplay_running = false;
                self.autoplay_notice = "Demo finished.".into();
            }
            Some(Err(error)) => {
                self.autoplay_running = false;
                self.autoplay_notice = format!("Demo stopped: {error}");
            }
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
            let deployment_is_complete = self.network.as_ref().is_some_and(|network| {
                self.setup.deployments[usize::from(network.credentials.player == Player::Black)]
                    .len()
                    == ROSTER.len()
            });
            if should_restore_submitted_deployment(
                deployment_required,
                self.network_deployment_submitted,
                deployment_is_complete,
            ) {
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
                gotg_client::NetworkStatus::Rejected => {
                    "The server no longer accepts this room. Create or join a new one.".into()
                }
                gotg_client::NetworkStatus::SeatTaken => {
                    "This seat was opened by another client, so this one stopped.".into()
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
        allow_deployment_drag: bool,
    ) -> (Option<Position>, Option<(Position, Position)>) {
        let available = ui.available_size();
        let cell = board_cell(available);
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
                    if allow_deployment_drag {
                        is_legal_deployment_destination(pieces, from, position)
                    } else {
                        view.is_some_and(|view| is_legal_move_destination(view, from, position))
                    }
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
                                piece_rect(cell_rect),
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
                            cell * 0.29,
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
                let draggable = if allow_deployment_drag {
                    pieces
                        .iter()
                        .any(|(at, _, rank)| *at == position && rank.is_some())
                } else {
                    view.is_some_and(|view| {
                        pieces.iter().any(|(at, owner, rank)| {
                            *at == position && *owner == view.viewer && rank.is_some()
                        }) && matches!(&view.state, ViewGameState::InProgress { turn, .. } if *turn == view.viewer)
                    })
                };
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
                            let is_legal = if allow_deployment_drag {
                                is_legal_deployment_destination(pieces, from, to)
                            } else {
                                view.is_some_and(|view| is_legal_move_destination(view, from, to))
                            };
                            if is_legal {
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
            // Input events repaint too, so step by elapsed time, not by frame.
            let now = Instant::now();
            if autoplay_wait(self.autoplay_last_step, now).is_zero() {
                self.autoplay_step();
                self.autoplay_last_step = Some(now);
            }
            root.ctx()
                .request_repaint_after(autoplay_wait(self.autoplay_last_step, now));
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
                            ui.label("First move (every new match)");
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
                        ui.separator();
                        if ui.button("Begin local hot-seat").clicked() {
                            self.local_mode = LocalMode::HotSeat;
                            self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
                            self.begin_deployment(Player::White);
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
                                self.begin_deployment(human);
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
                            let displayed_army = self
                                .deployment_draft
                                .as_ref()
                                .map_or_else(Vec::new, |draft| draft.pieces().to_vec());
                            let cells: Vec<_> = displayed_army.iter().map(|item| (item.position, player, Some(item.piece))).collect();
                            let (clicked, dropped) = self.board(
                                ui,
                                &cells,
                                self.selected,
                                None,
                                true,
                            );
                            if let Some((from, to)) = dropped {
                                let result = self
                                    .deployment_draft
                                    .as_mut()
                                    .map(|draft| draft.move_piece(from, to));
                                match result {
                                    Some(Ok(())) => {
                                        self.selected = None;
                                        self.sync_deployment_draft();
                                        self.notice = "Piece moved. Continue editing or finalize the deployment.".into();
                                    }
                                    Some(Err(error)) => self.notice = error.to_string(),
                                    None => self.notice = "No deployment draft is active.".into(),
                                }
                            } else if let Some(position) = clicked {
                                if self
                                    .deployment_draft
                                    .as_ref()
                                    .is_some_and(|draft| draft.pieces().iter().any(|piece| piece.position == position))
                                {
                                    self.selected = if self.selected == Some(position) {
                                        None
                                    } else {
                                        Some(position)
                                    };
                                    self.notice = if self.selected.is_some() {
                                        "Piece selected. Click an empty home square or drag the piece to move it; you can also return it to the unplaced roster.".into()
                                    } else {
                                        "Piece deselected.".into()
                                    };
                                } else if let Some(from) = self.selected {
                                    let result = self
                                        .deployment_draft
                                        .as_mut()
                                        .map(|draft| draft.move_piece(from, position));
                                    match result {
                                        Some(Ok(())) => {
                                            self.selected = None;
                                            self.sync_deployment_draft();
                                            self.notice = "Piece moved. Continue editing or finalize the deployment.".into();
                                        }
                                        Some(Err(error)) => self.notice = error.to_string(),
                                        None => self.notice = "No deployment draft is active.".into(),
                                    }
                                } else {
                                    let result = self
                                        .deployment_draft
                                        .as_mut()
                                        .map(|draft| draft.place_next(position));
                                    match result {
                                        Some(Ok(piece)) => {
                                            let placed = self
                                                .deployment_draft
                                                .as_ref()
                                                .map_or(0, |draft| draft.pieces().len());
                                            self.sync_deployment_draft();
                                            self.notice = format!(
                                                "Placed {piece:?} ({placed}/21). Keep editing or finalize when ready."
                                            );
                                        }
                                        Some(Err(error)) => self.notice = error.to_string(),
                                        None => self.notice = "No deployment draft is active.".into(),
                                    }
                                }
                            }
                            ui.add_space(20.0);
                            side_panel(ui, |ui| {
                                ui.heading(format!("{player:?} deployment"));
                                ui.label("Your ranks remain hidden from the next player.");
                                let draft_complete = self
                                        .deployment_draft
                                        .as_ref()
                                        .is_some_and(DeploymentDraft::is_complete);
                                    if ui
                                        .add_enabled(
                                            self.deployment_draft
                                                .as_ref()
                                                .is_some_and(DeploymentDraft::can_automate),
                                            egui::Button::new("Randomize / reroll automated pieces"),
                                        )
                                        .clicked()
                                    {
                                        if let Some(draft) = self.deployment_draft.as_mut() {
                                            draft.fill_randomly();
                                        }
                                        self.sync_deployment_draft();
                                        self.selected = None;
                                        self.notice = "Random completion added to the editable draft. Review or edit it, then finalize.".into();
                                    }
                                    ui.separator();
                                    ui.label("Intelligence level");
                                    let old_level = self.intelligence_level;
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
                                    let old_budget = self.smart_budget;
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
                                    let smart_settings_changed = old_level != self.intelligence_level
                                        || old_budget != self.smart_budget;
                                    if smart_settings_changed {
                                        self.smart_ordinal = 0;
                                        if self
                                            .deployment_draft
                                            .as_ref()
                                            .is_some_and(DeploymentDraft::can_automate)
                                        {
                                            self.deploy_smart_candidate(player);
                                        }
                                    }
                                    if self.selected.is_some()
                                        && ui.button("Remove selected piece…").clicked()
                                    {
                                        self.pending_deployment_removal = self.selected;
                                    }
                                    if ui
                                        .add_enabled(
                                            draft_complete,
                                            egui::Button::new("Finalize / Confirm deployment"),
                                        )
                                        .clicked()
                                    {
                                        self.finalize_deployment(player);
                                    }
                                    let has_draft_pieces = self
                                        .deployment_draft
                                        .as_ref()
                                        .is_some_and(|draft| !draft.pieces().is_empty());
                                    if ui
                                        .add_enabled(
                                            has_draft_pieces,
                                            egui::Button::new("Discard deployment…"),
                                        )
                                        .clicked()
                                    {
                                        self.confirm_discard_deployment = true;
                                    }
                                ui.separator();
                                ui.label("Smart deployment");
                                ui.label("Changing settings or choosing Previous/Next applies a Smart deployment to this draft.");
                                let smart_enabled = self
                                    .deployment_draft
                                    .as_ref()
                                    .is_some_and(DeploymentDraft::can_automate);
                                ui.label(format!(
                                    "Candidate {} · {}",
                                    self.smart_ordinal + 1,
                                    local_play::smart_strategy(
                                        self.intelligence_level,
                                        self.smart_ordinal
                                    )
                                    .name()
                                ));
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(
                                            smart_enabled && self.smart_ordinal > 0,
                                            egui::Button::new("Previous"),
                                        )
                                        .clicked()
                                    {
                                        self.smart_ordinal -= 1;
                                        self.deploy_smart_candidate(player);
                                    }
                                    if ui
                                        .add_enabled(smart_enabled, egui::Button::new("Next"))
                                        .clicked()
                                    {
                                        self.reroll_smart_deployment(player);
                                    }
                                });
                                ui.separator();
                                if let Some(piece) = self
                                    .deployment_draft
                                    .as_ref()
                                    .and_then(DeploymentDraft::next_piece)
                                {
                                    ui.label("Next piece");
                                    if let Some(texture) = self.preview_textures.get(&(player, piece)) {
                                        ui.image((texture.id(), Vec2::new(150.0, 100.0)));
                                    }
                                    ui.strong(format!("{piece:?}"));
                                }
                                ui.label(format!(
                                    "Placed: {}/21",
                                    displayed_army.len()
                                ));
                                ui.label(format!(
                                    "Empty home squares: {}",
                                    27usize.saturating_sub(displayed_army.len())
                                ));
                                ui.label("Click an empty home square to place the next piece. Move any placed piece by selecting it and clicking an empty home square, or by dragging it there.");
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
                                    self.begin_deployment(Player::Black);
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
                                .map(AutoplaySession::demo_display_frame)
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
                                    self.board(ui, &pieces, self.selected, Some(&view), false);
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
                                side_panel(ui, |ui| {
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

        if let Some(position) = self.pending_deployment_removal {
            egui::Window::new("Remove placed piece?")
                .collapsible(false)
                .resizable(false)
                .show(root.ctx(), |ui| {
                    ui.label("This piece will return to the unplaced roster.");
                    ui.horizontal(|ui| {
                        if ui.button("Remove piece").clicked() {
                            let removed = self
                                .deployment_draft
                                .as_mut()
                                .and_then(|draft| draft.remove_piece(position).ok());
                            self.pending_deployment_removal = None;
                            self.selected = None;
                            if let Some(piece) = removed {
                                self.sync_deployment_draft();
                                self.notice =
                                    format!("Returned {:?} to the unplaced roster.", piece.piece);
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.pending_deployment_removal = None;
                        }
                    });
                });
        }

        if self.confirm_discard_deployment {
            egui::Window::new("Discard deployment draft?")
                .collapsible(false)
                .resizable(false)
                .show(root.ctx(), |ui| {
                    ui.label("All pieces in this draft will return to the unplaced roster.");
                    ui.horizontal(|ui| {
                        if ui.button("Discard deployment").clicked() {
                            if let Some(draft) = self.deployment_draft.as_mut() {
                                *draft = DeploymentDraft::new(draft.player());
                            }
                            self.confirm_discard_deployment = false;
                            self.selected = None;
                            self.sync_deployment_draft();
                            self.notice = "Deployment draft discarded.".into();
                        }
                        if ui.button("Keep editing").clicked() {
                            self.confirm_discard_deployment = false;
                        }
                    });
                });
        }
    }
}

/// Width kept free beside the board, including the gap before the side panel.
const SIDE_PANEL_SPACE: f32 = 300.0;
const MIN_CELL: f32 = 36.0;

/// Largest square cell that fits the 9x8 board next to the side panel.
fn board_cell(available: Vec2) -> f32 {
    ((available.x - SIDE_PANEL_SPACE) / 9.0)
        .min(available.y / 8.0)
        .floor()
        .max(MIN_CELL)
}

/// The 3:2 piece art, centred in its square so it is not stretched.
fn piece_rect(cell: Rect) -> Rect {
    let width = cell.width() - 4.0;
    Rect::from_center_size(cell.center(), Vec2::new(width, width * 2.0 / 3.0))
}

fn side_panel(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt("side-panel")
        .show(ui, |ui| ui.vertical(contents));
}

fn is_legal_deployment_destination(
    pieces: &[(Position, Player, Option<Piece>)],
    from: Position,
    to: Position,
) -> bool {
    let Some((_, owner, Some(_))) = pieces.iter().find(|(position, _, _)| *position == from) else {
        return false;
    };
    let in_home = match owner {
        Player::White => to.row <= 2,
        Player::Black => to.row >= 5,
    };
    in_home && pieces.iter().all(|(position, _, _)| *position != to)
}

/// Time left before autoplay may take its next step; zero means step now.
fn autoplay_wait(last_step: Option<Instant>, now: Instant) -> Duration {
    last_step.map_or(Duration::ZERO, |last| {
        AUTOPLAY_STEP_INTERVAL.saturating_sub(now.saturating_duration_since(last))
    })
}

fn draw_autoplay_frame(app: &mut GameApp, ui: &mut egui::Ui, frame: DemoDisplayFrame) {
    let pieces: Vec<_> = frame
        .pieces
        .iter()
        .map(|piece| (piece.position, piece.owner, Some(piece.rank)))
        .collect();
    ui.horizontal_top(|ui| {
        let _ = app.board(ui, &pieces, None, None, false);
        ui.add_space(20.0);
        side_panel(ui, |ui| {
            ui.heading("Intelligence demo");
            ui.label("Local demo: both armies' ranks are visible.");
            if let ViewGameState::InProgress { turn, .. } = frame.state {
                ui.label(format!("{turn:?} agent to move"));
            }
            if let Some(demo_setup) = app.demo_setup {
                for player in [Player::White, Player::Black] {
                    ui.horizontal_wrapped(|ui| {
                        let ordinal = demo_setup.ordinal(player);
                        ui.label(format!(
                            "{player:?} formation {} · {}",
                            ordinal + 1,
                            demo_setup.strategy(player).name()
                        ));
                        if ui
                            .add_enabled(ordinal > 0, egui::Button::new("Previous"))
                            .clicked()
                        {
                            app.change_demo_candidate(|demo| demo.previous_candidate(player));
                        }
                        if ui.button("Next").clicked() {
                            app.change_demo_candidate(|demo| demo.next_candidate(player));
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Start game").clicked() {
                        app.demo_setup = None;
                        app.autoplay_running = true;
                        app.autoplay_last_step = None;
                        ui.ctx().request_repaint();
                    }
                    if ui.button("Back").clicked() {
                        app.demo_setup = None;
                        app.autoplay = None;
                        app.local_mode = LocalMode::HotSeat;
                        app.screen = Screen::FirstTurn;
                    }
                });
            } else {
                ui.horizontal_wrapped(|ui| {
                    if app.autoplay_running {
                        if ui.button("Pause").clicked() {
                            app.autoplay_running = false;
                        }
                        ui.label("Step is available while paused.");
                    } else if ui.button("Play").clicked() {
                        app.autoplay_running = true;
                        app.autoplay_last_step = None;
                        ui.ctx().request_repaint();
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
            }
            if let Some(transition) = frame.last_transition {
                if let Some(challenge) = transition.challenge {
                    ui.label(format!("Public challenge result: {challenge:?}"));
                }
                if let Some(result) = transition.game_over {
                    ui.heading(format!("Game over: {result:?}"));
                    app.autoplay_running = false;
                }
            }
            let steps = app.autoplay.as_ref().map_or(0, AutoplaySession::steps);
            ui.label(format!("Steps: {steps} / {AUTOPLAY_STEP_LIMIT}"));
            ui.label(&app.autoplay_notice);
        });
    });
}

fn main() -> eframe::Result {
    let viewport = app_icon()
        .map(|icon| egui::ViewportBuilder::default().with_icon(icon))
        .unwrap_or_default()
        .with_inner_size([1024.0, 720.0])
        .with_min_inner_size([800.0, 600.0]);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoplay_waits_for_the_full_interval_between_steps() {
        let start = Instant::now();
        assert_eq!(autoplay_wait(None, start), Duration::ZERO);
        // An early repaint, such as one caused by mouse movement.
        let early = start + Duration::from_millis(16);
        assert_eq!(
            autoplay_wait(Some(start), early),
            AUTOPLAY_STEP_INTERVAL - Duration::from_millis(16)
        );
        let due = start + AUTOPLAY_STEP_INTERVAL;
        assert_eq!(autoplay_wait(Some(start), due), Duration::ZERO);
    }

    #[test]
    fn deployment_drag_allows_repositioning_only_to_an_empty_home_square() {
        let from = Position { row: 1, col: 1 };
        let occupied = Position { row: 2, col: 2 };
        let pieces = vec![
            (from, Player::White, Some(Piece::Spy)),
            (occupied, Player::White, Some(Piece::Flag)),
        ];

        assert!(is_legal_deployment_destination(
            &pieces,
            from,
            Position { row: 0, col: 8 }
        ));
        assert!(!is_legal_deployment_destination(&pieces, from, occupied));
        assert!(!is_legal_deployment_destination(
            &pieces,
            from,
            Position { row: 3, col: 1 }
        ));
        assert!(!is_legal_deployment_destination(
            &pieces,
            Position { row: 4, col: 4 },
            Position { row: 1, col: 4 }
        ));
    }

    #[test]
    fn finalization_routes_to_network_practice_or_private_hotseat_handoff() {
        assert_eq!(
            finalization_effect(true, LocalMode::HotSeat, Player::White),
            FinalizationEffect::SubmitNetwork
        );
        assert_eq!(
            finalization_effect(false, LocalMode::Practice(Player::Black), Player::Black),
            FinalizationEffect::StartPractice(Player::Black)
        );
        assert_eq!(
            finalization_effect(false, LocalMode::HotSeat, Player::White),
            FinalizationEffect::Handoff(Player::Black)
        );
    }

    #[test]
    fn reconnect_only_resubmits_a_previously_finalized_complete_deployment() {
        assert!(!should_restore_submitted_deployment(true, false, true));
        assert!(!should_restore_submitted_deployment(true, true, false));
        assert!(!should_restore_submitted_deployment(false, true, true));
        assert!(should_restore_submitted_deployment(true, true, true));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn board_grows_with_the_window_and_leaves_room_for_the_panel() {
        let small = board_cell(Vec2::new(760.0, 510.0));
        let large = board_cell(Vec2::new(1880.0, 1040.0));
        assert!(large > small);
        assert!(small * 9.0 + SIDE_PANEL_SPACE <= 760.0);
        assert!(large * 8.0 <= 1040.0);
    }
}
