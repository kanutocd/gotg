use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
    MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use gotg_client::{
    is_legal_move_destination, place_deployment_piece, randomize_deployment, ClientConfig,
    ClientSession, ClientStartupMode, ClientStatus, DeploymentError, HotSeatSetup,
};
use gotg_core::{GameAction, PieceId, PlacedPiece, ROSTER};
use gotg_intelligence::{
    AutoplayMatch, CandidateBudget, DeploymentCandidate, IntelligenceLevel, ManualPlacement,
    PracticeMatch, PracticePolicy,
};
use gotg_protocol::{
    ChallengeResult, ClientCommand, DeploymentPiece, MaskedPiece, Piece, Player, PlayerView,
    Position, ServerEvent, ViewGameState, PROTOCOL_VERSION,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::{Frame, Terminal};
use std::io::{self, Stdout, Write};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    FirstTurn,
    PracticeSetup,
    DemoSetup,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
    Demo,
    Finished,
    Waiting,
}

struct App {
    screen: Screen,
    setup: HotSeatSetup,
    session: Option<ClientSession>,
    cursor: Position,
    selected: Option<Position>,
    drag_from: Option<Position>,
    confirm_resignation: bool,
    notice: String,
    network: Option<gotg_client::NetworkConnection>,
    network_player: Option<Player>,
    room_code: Option<String>,
    config: ClientConfig,
    practice_settings: Option<PracticeSettings>,
    practice: Option<PracticeMatch>,
    autoplay: Option<AutoplayMatch>,
    human_side: Player,
    intelligence_level: IntelligenceLevel,
    white_level: IntelligenceLevel,
    black_level: IntelligenceLevel,
    candidate_budget: usize,
    smart_candidate: Option<DeploymentCandidate>,
    smart_ordinal: u64,
    autoplay_running: bool,
    autoplay_steps: usize,
}

#[derive(Clone, Copy)]
struct PracticeSettings {
    human: Player,
    level: IntelligenceLevel,
    budget: CandidateBudget,
}

#[derive(Clone, Copy)]
struct BoardPiece {
    owner: Player,
    piece: Piece,
    position: Position,
}

impl App {
    fn new() -> Self {
        Self {
            screen: Screen::FirstTurn,
            setup: HotSeatSetup::default(),
            session: None,
            cursor: Position { row: 1, col: 4 },
            selected: None,
            drag_from: None,
            confirm_resignation: false,
            notice: "Choose who moves first with ←/→ or scroll, then press Enter.".into(),
            network: None,
            network_player: None,
            room_code: None,
            config: ClientConfig::default(),
            practice_settings: None,
            practice: None,
            autoplay: None,
            human_side: Player::White,
            intelligence_level: IntelligenceLevel::Practice,
            white_level: IntelligenceLevel::Practice,
            black_level: IntelligenceLevel::Standard,
            candidate_budget: 32,
            smart_candidate: None,
            smart_ordinal: 0,
            autoplay_running: false,
            autoplay_steps: 0,
        }
    }

    fn handle(&mut self, key: KeyCode) -> bool {
        if key == KeyCode::Char('q') {
            return false;
        }
        if self.confirm_resignation {
            match key {
                KeyCode::Char('y') | KeyCode::Enter => {
                    self.confirm_resignation = false;
                    self.send_command(ClientCommand::Resign);
                }
                KeyCode::Char('n') | KeyCode::Esc => {
                    self.confirm_resignation = false;
                    self.notice = "Resignation cancelled.".into();
                }
                _ => {}
            }
            return true;
        }
        if key == KeyCode::Esc {
            return false;
        }
        match self.screen {
            Screen::FirstTurn => match key {
                KeyCode::Char('n') => self.start_network(None),
                KeyCode::Char('i') => {
                    self.screen = Screen::PracticeSetup;
                    self.notice =
                        "Practice setup: s side · l level · b budget · f first turn · Enter start."
                            .into();
                }
                KeyCode::Char('a') => {
                    self.screen = Screen::DemoSetup;
                    self.notice =
                        "Demo setup: w/k levels · b budget · f first turn · Enter start.".into();
                }
                KeyCode::Char('j') => {
                    let room = self.config.room_code.clone();
                    if room.is_none() {
                        self.notice = "Set GOTG_ROOM_CODE to the room code, then press j.".into();
                    } else {
                        self.start_network(room);
                    }
                }
                KeyCode::Left | KeyCode::Right => {
                    self.setup.first_player = self.setup.first_player.opponent();
                }
                KeyCode::Enter => {
                    self.screen = Screen::Deploy(Player::White);
                    self.cursor = home_start(Player::White);
                    self.notice =
                        "Click a home square to place, or use arrows and Enter. Press r to randomize."
                            .into();
                }
                _ => {}
            },
            Screen::PracticeSetup => self.handle_practice_setup(key),
            Screen::DemoSetup => self.handle_demo_setup(key),
            Screen::Deploy(player) => self.handle_deploy(player, key),
            Screen::Waiting => {}
            Screen::Handoff(player, during_setup) => {
                if key == KeyCode::Enter {
                    if during_setup && player == Player::Black {
                        self.screen = Screen::Deploy(Player::Black);
                        self.cursor = home_start(Player::Black);
                        self.notice = "Private deployment for Black. Press Enter to begin.".into();
                    } else if during_setup {
                        let [white, black] = std::mem::replace(
                            &mut self.setup.deployments,
                            [Vec::with_capacity(21), Vec::with_capacity(21)],
                        );
                        match ClientSession::hot_seat(white, black, self.setup.first_player) {
                            Ok(session) => {
                                let viewer = session
                                    .displayed_player()
                                    .unwrap_or(self.setup.first_player);
                                self.session = Some(session);
                                self.screen = Screen::Handoff(viewer, false);
                                self.notice = format!(
                                    "Pass the device to {viewer:?}. Press Enter when ready."
                                );
                            }
                            Err(error) => {
                                self.screen = Screen::Deploy(Player::White);
                                self.notice = format!("Setup failed: {error}");
                            }
                        }
                    } else {
                        self.screen = Screen::Playing;
                        self.notice = "Your turn. Click a piece or select it with Enter.".into();
                    }
                }
            }
            Screen::Playing => self.handle_play(key),
            Screen::Demo => self.handle_demo(key),
            Screen::Finished => return false,
        }
        true
    }

    fn handle_mouse(&mut self, mouse: MouseEvent, area: Rect) -> bool {
        if self.confirm_resignation {
            return true;
        }
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                if matches!(self.screen, Screen::Deploy(_) | Screen::Playing) {
                    let board = board_and_sidebar_areas(main_area(area))[0];
                    if let Some(position) = board_position(board, mouse.column, mouse.row) {
                        self.cursor = position;
                        if self.screen == Screen::Playing && self.current_turn_piece(position) {
                            self.selected = Some(position);
                            self.drag_from = Some(position);
                            self.notice =
                                "Drag to a destination and release, or click a destination.".into();
                            return true;
                        }
                        return self.handle(KeyCode::Enter);
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved
                if self.drag_from.is_some() =>
            {
                let board = board_and_sidebar_areas(main_area(area))[0];
                if let Some(position) = board_position(board, mouse.column, mouse.row) {
                    self.cursor = position;
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(from) = self.drag_from.take() {
                    let board = board_and_sidebar_areas(main_area(area))[0];
                    match board_position(board, mouse.column, mouse.row) {
                        Some(to) if to != from => {
                            self.cursor = to;
                            return self.handle(KeyCode::Enter);
                        }
                        Some(_) => {
                            self.cursor = from;
                            self.notice =
                                "Piece selected. Drag to a destination or click one.".into();
                        }
                        None => {
                            self.selected = None;
                            self.notice =
                                "Drag canceled; release on a board square to move.".into();
                        }
                    }
                }
            }
            MouseEventKind::ScrollUp => {
                let key = if self.screen == Screen::FirstTurn {
                    KeyCode::Left
                } else {
                    KeyCode::Up
                };
                return self.handle(key);
            }
            MouseEventKind::ScrollDown => {
                let key = if self.screen == Screen::FirstTurn {
                    KeyCode::Right
                } else {
                    KeyCode::Down
                };
                return self.handle(key);
            }
            MouseEventKind::ScrollLeft => return self.handle(KeyCode::Left),
            MouseEventKind::ScrollRight => return self.handle(KeyCode::Right),
            _ => {}
        }
        true
    }

    fn handle_practice_setup(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('s') => self.human_side = self.human_side.opponent(),
            KeyCode::Char('l') => self.intelligence_level = cycle_level(self.intelligence_level),
            KeyCode::Char('b') => self.candidate_budget = cycle_budget(self.candidate_budget),
            KeyCode::Char('f') => self.setup.first_player = self.setup.first_player.opponent(),
            KeyCode::Enter => self.start_practice(),
            _ => {}
        }
        if self.screen == Screen::PracticeSetup {
            self.notice = format!(
                "Human {:?} · {} intelligence · budget {} · {:?} moves first. s/l/b/f change settings; Enter starts.",
                self.human_side,
                level_name(self.intelligence_level),
                self.candidate_budget,
                self.setup.first_player
            );
        }
    }

    fn handle_demo_setup(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('w') => self.white_level = cycle_level(self.white_level),
            KeyCode::Char('k') => self.black_level = cycle_level(self.black_level),
            KeyCode::Char('b') => self.candidate_budget = cycle_budget(self.candidate_budget),
            KeyCode::Char('f') => self.setup.first_player = self.setup.first_player.opponent(),
            KeyCode::Enter => self.start_autoplay(),
            _ => {}
        }
        if self.screen == Screen::DemoSetup {
            self.notice = format!(
                "White {} · Black {} · budget {} · {:?} moves first. w/k/b/f change settings; Enter starts.",
                level_name(self.white_level),
                level_name(self.black_level),
                self.candidate_budget,
                self.setup.first_player
            );
        }
    }

    fn start_practice(&mut self) {
        let Some(budget) = CandidateBudget::new(self.candidate_budget) else {
            self.notice = "Choose a valid finite decision budget.".into();
            return;
        };
        self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
        self.session = None;
        self.network = None;
        self.practice = None;
        self.autoplay = None;
        self.practice_settings = Some(PracticeSettings {
            human: self.human_side,
            level: self.intelligence_level,
            budget,
        });
        self.smart_candidate = None;
        self.smart_ordinal = 0;
        self.selected = None;
        self.cursor = home_start(self.human_side);
        self.screen = Screen::Deploy(self.human_side);
        self.notice = format!(
            "Deploy {:?} for {} intelligence. p preview · r randomize.",
            self.human_side,
            level_name(self.intelligence_level)
        );
    }

    fn start_autoplay(&mut self) {
        let Some(budget) = CandidateBudget::new(self.candidate_budget) else {
            self.notice = "Choose a valid finite decision budget.".into();
            return;
        };
        let white = match PracticePolicy::with_level(0xD3A0, budget, self.white_level)
            .deployment_candidate(Player::White, &[], 0)
        {
            Ok(candidate) => candidate,
            Err(error) => {
                self.notice = format!("Could not generate White's deployment: {error}");
                return;
            }
        };
        let black = match PracticePolicy::with_level(0xD3A1, budget, self.black_level)
            .deployment_candidate(Player::Black, &[], 0)
        {
            Ok(candidate) => candidate,
            Err(error) => {
                self.notice = format!("Could not generate Black's deployment: {error}");
                return;
            }
        };
        match AutoplayMatch::new_with_levels(
            placed_pieces(Player::White, candidate_deployment(&white)),
            placed_pieces(Player::Black, candidate_deployment(&black)),
            self.setup.first_player,
            0xD3A0,
            0xD3A1,
            budget,
            [self.white_level, self.black_level],
        ) {
            Ok(autoplay) => {
                self.practice_settings = None;
                self.practice = None;
                self.session = None;
                self.network = None;
                self.smart_candidate = None;
                self.autoplay = Some(autoplay);
                self.autoplay_running = false;
                self.autoplay_steps = 0;
                self.screen = Screen::Demo;
                self.notice = "Local two-agent demo ready. p play · s step · x stop.".into();
            }
            Err(error) => self.notice = format!("Could not start local demo: {error}"),
        }
    }

    fn handle_demo(&mut self, key: KeyCode) {
        match key {
            KeyCode::Char('p') => {
                let finished = self.autoplay.as_ref().is_some_and(|autoplay| {
                    matches!(
                        autoplay.demo_display_frame().state,
                        ViewGameState::Finished(_)
                    )
                });
                if !finished && self.autoplay_steps < 500 {
                    self.autoplay_running = !self.autoplay_running;
                    self.notice = if self.autoplay_running {
                        "Demo playing. p pause · x stop.".into()
                    } else {
                        "Demo paused. s step · p play · x stop.".into()
                    };
                }
            }
            KeyCode::Char('s') if !self.autoplay_running => self.autoplay_step(),
            KeyCode::Char('x') => {
                self.autoplay_running = false;
                self.autoplay = None;
                self.screen = Screen::FirstTurn;
                self.notice = "Demo stopped.".into();
            }
            _ => {}
        }
    }

    fn autoplay_step(&mut self) {
        const STEP_LIMIT: usize = 500;
        if self.autoplay_steps >= STEP_LIMIT {
            self.autoplay_running = false;
            self.notice = format!(
                "Demo stopped at {STEP_LIMIT} steps. Presentation limit; the game is not finished."
            );
            return;
        }
        let Some(autoplay) = self.autoplay.as_mut() else {
            return;
        };
        match autoplay.step() {
            Ok(step) => {
                self.autoplay_steps += 1;
                if let ViewGameState::Finished(reason) = step.frame.state {
                    self.autoplay_running = false;
                    self.notice = format!("Demo game over: {reason:?}");
                } else if self.autoplay_steps == STEP_LIMIT {
                    self.autoplay_running = false;
                    self.notice = format!(
                        "Demo stopped at {STEP_LIMIT} steps. Presentation limit; the game is not finished."
                    );
                } else {
                    self.notice = format!("Step {}: {:?} moved.", self.autoplay_steps, step.actor);
                }
            }
            Err(error) => {
                self.autoplay_running = false;
                self.notice = format!("Demo stopped: {error}");
            }
        }
    }

    fn current_turn_piece(&self, position: Position) -> bool {
        let Some(view) = self.current_view() else {
            return false;
        };
        let ViewGameState::InProgress { turn, .. } = view.state else {
            return false;
        };
        view.pieces
            .iter()
            .any(|piece| piece.owner == turn && piece.position == position)
    }

    fn current_view(&self) -> Option<PlayerView> {
        self.practice
            .as_ref()
            .map(PracticeMatch::human_view)
            .or_else(|| self.session.as_ref().and_then(ClientSession::view).cloned())
    }

    fn handle_deploy(&mut self, player: Player, key: KeyCode) {
        if self.smart_candidate.is_some() {
            match key {
                KeyCode::Char('a') => self.accept_smart_deployment(player),
                KeyCode::Char('n') => self.reroll_smart_deployment(player),
                KeyCode::Char('x') => {
                    self.smart_candidate = None;
                    self.notice = "Smart preview discarded; manual placements kept.".into();
                }
                _ => {
                    self.notice = "Preview active: a accept · n next candidate · x discard.".into();
                }
            }
            return;
        }
        match key {
            KeyCode::Char('p') if self.practice_settings.is_some() => {
                self.preview_smart_deployment(player)
            }
            KeyCode::Char('r') => {
                randomize_deployment(&mut self.setup.deployments, player);
                self.deployment_completed(player);
            }
            KeyCode::Left => self.cursor.col = self.cursor.col.saturating_sub(1),
            KeyCode::Right => self.cursor.col = (self.cursor.col + 1).min(8),
            KeyCode::Up => self.cursor.row = (self.cursor.row + 1).min(home_end(player)),
            KeyCode::Down => {
                self.cursor.row = self
                    .cursor
                    .row
                    .saturating_sub(1)
                    .max(home_start(player).row)
            }
            KeyCode::Enter => {
                match place_deployment_piece(&mut self.setup.deployments, player, self.cursor) {
                    Err(DeploymentError::Occupied) => {
                        self.notice =
                            "That square is already occupied. Move the cursor to an empty square."
                                .into()
                    }
                    Err(DeploymentError::OutsideHome) => {
                        self.notice = "Choose a square in your home rows.".into()
                    }
                    Err(DeploymentError::Complete) => {}
                    Ok(piece) => {
                        let placed = self.setup.deployments[player_index(player)].len();
                        if placed == ROSTER.len() {
                            self.deployment_completed(player);
                        } else {
                            self.notice = format!("Placed {} of 21: {piece:?}", placed);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn preview_smart_deployment(&mut self, player: Player) {
        let Some(settings) = self.practice_settings else {
            self.notice = "Smart deployment preview is available in practice mode.".into();
            return;
        };
        let manual: Vec<_> = self.setup.deployments[player_index(player)]
            .iter()
            .map(|placement| ManualPlacement {
                piece: placement.piece,
                position: placement.position,
            })
            .collect();
        match PracticePolicy::with_level(0x51A1, settings.budget, settings.level)
            .deployment_candidate(player, &manual, self.smart_ordinal)
        {
            Ok(candidate) => {
                self.smart_candidate = Some(candidate);
                self.notice = format!(
                    "Smart candidate {}: a accept · n next · x discard.",
                    self.smart_ordinal + 1
                );
            }
            Err(error) => self.notice = format!("Could not preview deployment: {error}"),
        }
    }

    fn reroll_smart_deployment(&mut self, player: Player) {
        if self.smart_candidate.is_none() {
            self.notice = "Press p to preview before requesting another candidate.".into();
            return;
        }
        self.smart_candidate = None;
        self.smart_ordinal = self.smart_ordinal.wrapping_add(1);
        self.preview_smart_deployment(player);
    }

    fn accept_smart_deployment(&mut self, player: Player) {
        let Some(candidate) = self.smart_candidate.take() else {
            self.notice = "Press p to preview a deployment first.".into();
            return;
        };
        self.setup.deployments[player_index(player)] = candidate_deployment(&candidate);
        self.deployment_completed(player);
    }

    fn deployment_completed(&mut self, player: Player) {
        if self.practice_settings.is_some() {
            self.start_practice_match(player);
        } else if let Some(network) = &self.network {
            let pieces = self.setup.deployments[player_index(player)].clone();
            let message = gotg_protocol::ClientMessage {
                version: PROTOCOL_VERSION,
                command: ClientCommand::Deploy { pieces },
            };
            match network.commands.send(message) {
                Ok(()) => {
                    self.screen = Screen::Waiting;
                    self.notice = format!("Deployment sent. Waiting for {:?}.", player.opponent());
                }
                Err(error) => self.notice = format!("Could not send deployment: {error}"),
            }
        } else {
            self.screen = Screen::Handoff(player.opponent(), true);
            self.notice = format!("{player:?} deployment is hidden. Pass the device.");
        }
    }

    fn start_practice_match(&mut self, player: Player) {
        let Some(settings) = self.practice_settings else {
            return;
        };
        let agent = settings.human.opponent();
        let candidate = match PracticePolicy::with_level(0xA17E, settings.budget, settings.level)
            .deployment_candidate(agent, &[], 0)
        {
            Ok(candidate) => candidate,
            Err(error) => {
                self.notice = format!("Could not generate intelligence deployment: {error}");
                return;
            }
        };
        let agent_deployment = candidate_deployment(&candidate);
        let human_deployment = self.setup.deployments[player_index(player)].clone();
        let (white, black) = if player == Player::White {
            (human_deployment, agent_deployment)
        } else {
            (agent_deployment, human_deployment)
        };
        match PracticeMatch::new_with_level(
            placed_pieces(Player::White, white),
            placed_pieces(Player::Black, black),
            self.setup.first_player,
            settings.human,
            0xA17E,
            settings.budget,
            settings.level,
        ) {
            Ok(practice) => {
                self.practice = Some(practice);
                self.screen = Screen::Playing;
                self.notice = format!(
                    "Practice started: {} intelligence, budget {}.",
                    level_name(settings.level),
                    settings.budget.limit()
                );
                self.advance_practice_agent();
            }
            Err(error) => self.notice = format!("Could not start intelligence practice: {error}"),
        }
    }

    fn advance_practice_agent(&mut self) {
        let Some(practice) = self.practice.as_mut() else {
            return;
        };
        let human_view = practice.human_view();
        if matches!(
            human_view.state,
            ViewGameState::InProgress { turn, .. } if turn == human_view.viewer.opponent()
        ) {
            match practice.agent_turn() {
                Ok(Some(transition)) => {
                    self.notice = match transition.challenge {
                        Some(ChallengeResult::AttackerWins) => {
                            "Intelligence challenge: attacker wins.".into()
                        }
                        Some(ChallengeResult::DefenderWins) => {
                            "Intelligence challenge: defender wins.".into()
                        }
                        Some(ChallengeResult::BothEliminated) => {
                            "Intelligence challenge: both pieces eliminated.".into()
                        }
                        None => "Intelligence moved.".into(),
                    };
                    if transition.game_over.is_some() {
                        self.screen = Screen::Finished;
                    }
                }
                Ok(None) => {}
                Err(error) => self.notice = format!("Intelligence stopped: {error}"),
            }
        }
    }

    fn start_network(&mut self, room: Option<String>) {
        match gotg_client::NetworkConnection::open(
            &self.config.server_url,
            room.as_deref(),
            self.setup.first_player,
        ) {
            Ok(network) => {
                self.network_player = Some(network.credentials.player);
                self.room_code = Some(network.credentials.room_code.clone());
                let player = network.credentials.player;
                self.session = Some(ClientSession::network(player));
                self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
                self.screen = Screen::Deploy(player);
                self.cursor = home_start(player);
                self.notice = format!(
                    "Room {} as {:?}. Deploy privately.",
                    network.credentials.room_code, player
                );
                self.network = Some(network);
            }
            Err(error) => self.notice = error,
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
            if let Some(session) = &mut self.session {
                if let Err(error) = session.receive(message) {
                    self.notice = error.to_string();
                    continue;
                }
                match session.status() {
                    ClientStatus::InProgress => self.screen = Screen::Playing,
                    ClientStatus::WaitingForOpponent | ClientStatus::SetupAccepted => {
                        self.screen = Screen::Waiting
                    }
                    ClientStatus::Finished => self.screen = Screen::Finished,
                    ClientStatus::Failed => {
                        self.notice = session.last_error().unwrap_or("Network error").to_owned()
                    }
                    _ => {}
                }
                if let Some((result, _)) = session.last_challenge() {
                    self.notice = format!("Challenge: {result:?}");
                }
            }
            if deployment_required {
                if let Some(player) = self.network_player {
                    let pieces = self.setup.deployments[player_index(player)].clone();
                    if pieces.len() == ROSTER.len() {
                        let message = gotg_protocol::ClientMessage {
                            version: PROTOCOL_VERSION,
                            command: ClientCommand::Deploy { pieces },
                        };
                        if let Some(network) = &self.network {
                            if let Err(error) = network.send(message) {
                                self.notice = format!("Could not resubmit deployment: {error}");
                            } else {
                                self.notice = "Deployment restored after reconnect.".into();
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

    fn handle_play(&mut self, key: KeyCode) {
        let Some(view) = self.current_view() else {
            return;
        };
        let turn = match &view.state {
            ViewGameState::InProgress { turn, .. } => *turn,
            ViewGameState::Finished(_) => {
                self.screen = Screen::Finished;
                return;
            }
            ViewGameState::Setup => return,
        };
        match key {
            KeyCode::Left => self.cursor.col = self.cursor.col.saturating_sub(1),
            KeyCode::Right => self.cursor.col = (self.cursor.col + 1).min(8),
            KeyCode::Up => self.cursor.row = (self.cursor.row + 1).min(7),
            KeyCode::Down => self.cursor.row = self.cursor.row.saturating_sub(1),
            KeyCode::Char('d') => self.send_command(ClientCommand::OfferDraw),
            KeyCode::Char('y') => self.send_command(ClientCommand::RespondDraw { accept: true }),
            KeyCode::Char('n') => self.send_command(ClientCommand::RespondDraw { accept: false }),
            KeyCode::Char('r') => {
                self.confirm_resignation = true;
                self.notice = "Resign from this match? Press y to confirm or n to cancel.".into();
            }
            KeyCode::Enter => {
                if let Some(from) = self.selected {
                    let to = self.cursor;
                    self.selected = None;
                    self.send_command(ClientCommand::Move { from, to });
                } else if view
                    .pieces
                    .iter()
                    .any(|p| p.owner == turn && p.position == self.cursor)
                {
                    self.selected = Some(self.cursor);
                    self.notice =
                        "Click an adjacent destination or move there and press Enter.".into();
                } else {
                    self.notice = "Select one of your visible pieces first.".into();
                }
            }
            _ => {}
        }
    }

    fn send_command(&mut self, command: ClientCommand) {
        if self.practice.is_some() {
            let player = self
                .practice
                .as_ref()
                .map(PracticeMatch::human_view)
                .map(|view| view.viewer);
            let Some(player) = player else { return };
            let action = match command {
                ClientCommand::Move { from, to } => GameAction::Move { player, from, to },
                ClientCommand::Resign => GameAction::Resign { player },
                ClientCommand::OfferDraw | ClientCommand::RespondDraw { .. } => {
                    self.notice = "Draw offers are unavailable in local practice.".into();
                    return;
                }
                ClientCommand::Deploy { .. } => {
                    self.notice = "Deployment is already complete.".into();
                    return;
                }
            };
            let result = self
                .practice
                .as_mut()
                .map(|practice| practice.human_action(action));
            match result {
                Some(Ok(transition)) => {
                    self.notice = transition.challenge.map_or_else(
                        || "Action accepted.".into(),
                        |challenge| format!("Challenge: {challenge:?}."),
                    );
                    if transition.game_over.is_some() {
                        self.screen = Screen::Finished;
                    } else {
                        self.advance_practice_agent();
                    }
                }
                Some(Err(error)) => self.notice = error.to_string(),
                None => {}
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
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match session.dispatch(command) {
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
                if let Some(result) = outcome.challenge {
                    self.notice = match result {
                        ChallengeResult::AttackerWins => "Challenge: attacker wins.".into(),
                        ChallengeResult::DefenderWins => "Challenge: defender wins.".into(),
                        ChallengeResult::BothEliminated => {
                            "Challenge: both pieces are eliminated.".into()
                        }
                    };
                } else {
                    self.notice = "Action accepted.".into();
                }
                if session.status() == ClientStatus::Finished {
                    self.screen = Screen::Finished;
                } else if let Some(player) = session.displayed_player() {
                    self.screen = Screen::Handoff(player, false);
                    self.notice = format!("Pass the device to {player:?}. Press Enter when ready.");
                }
            }
            Err(error) => self.notice = error.to_string(),
        }
    }
}

fn main() -> io::Result<()> {
    let config = ClientConfig::from_env_and_args().map_err(io::Error::other)?;
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = run(&mut terminal, config);
    let pointer_cleanup = set_mouse_pointer_grabbing(false);
    let mouse_cleanup = execute!(
        terminal.backend_mut(),
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let raw_mode_cleanup = disable_raw_mode();
    let cursor_cleanup = terminal.show_cursor();
    result?;
    pointer_cleanup?;
    mouse_cleanup?;
    raw_mode_cleanup?;
    cursor_cleanup
}

fn run(terminal: &mut Terminal<CrosstermBackend<Stdout>>, config: ClientConfig) -> io::Result<()> {
    let mut app = App::new();
    let mut pointer_grabbed = false;
    let mut last_demo_step = Instant::now();
    app.config = config.clone();
    app.setup.first_player = config.first_player;
    match config.startup_mode {
        ClientStartupMode::Interactive => {}
        ClientStartupMode::CreateRoom => app.start_network(None),
        ClientStartupMode::JoinRoom => app.start_network(config.room_code),
    }
    loop {
        app.poll_network();
        if app.autoplay_running && last_demo_step.elapsed() >= Duration::from_millis(450) {
            app.autoplay_step();
            last_demo_step = Instant::now();
        }
        terminal.draw(|frame| draw(frame, &app))?;
        if event::poll(Duration::from_millis(50))? {
            let keep_running = match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.handle(key.code),
                Event::Mouse(mouse) => {
                    let (width, height) = crossterm::terminal::size()?;
                    app.handle_mouse(mouse, Rect::new(0, 0, width, height))
                }
                _ => true,
            };
            let is_dragging = app.drag_from.is_some();
            if is_dragging != pointer_grabbed {
                set_mouse_pointer_grabbing(is_dragging)?;
                pointer_grabbed = is_dragging;
            }
            if !keep_running {
                return Ok(());
            }
        }
    }
}

fn set_mouse_pointer_grabbing(grabbing: bool) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    if grabbing {
        stdout.write_all(b"\x1b]22;>grabbing\x1b\\")?;
    } else {
        stdout.write_all(b"\x1b]22;<\x1b\\")?;
    }
    stdout.flush()
}

fn draw(frame: &mut Frame<'_>, app: &App) {
    let areas = screen_areas(frame.area());
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " GAME OF THE GENERALS ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("  ·  SALPAKAN"),
        ]))
        .block(Block::default().borders(Borders::BOTTOM)),
        areas[0],
    );
    match app.screen {
        Screen::FirstTurn => draw_choice(frame, app, areas[1]),
        Screen::PracticeSetup => draw_practice_setup(frame, app, areas[1]),
        Screen::DemoSetup => draw_demo_setup(frame, app, areas[1]),
        Screen::Deploy(player) => draw_deployment(frame, app, player, areas[1]),
        Screen::Handoff(player, _) => draw_handoff(frame, player, &app.notice, areas[1]),
        Screen::Waiting => frame.render_widget(
            Paragraph::new(format!(
                "{}\n\nRoom: {}\nWaiting for the other player and server.",
                app.notice,
                app.room_code.as_deref().unwrap_or("unknown")
            ))
            .block(
                Block::default()
                    .title("Network match")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true }),
            areas[1],
        ),
        Screen::Playing | Screen::Finished => draw_game(frame, app, areas[1]),
        Screen::Demo => draw_demo(frame, app, areas[1]),
    }
    frame.render_widget(
        Paragraph::new(format!(
            "{}   ·   click board select/place/move   wheel moves cursor   arrows/Enter   q quit",
            app.notice
        ))
        .block(Block::default().borders(Borders::TOP))
        .wrap(Wrap { trim: true }),
        areas[2],
    );
}

fn draw_choice(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let text = format!("Choose first turn\n\n   ◀  {:?}  ▶\n\nHot-seat: Enter\nPractice against intelligence: i\nWatch two agents: a\nCreate network room: n\nJoin room: set GOTG_ROOM_CODE, then j\nServer URL: GOTG_SERVER (default http://127.0.0.1:3000)\n\n{}", app.setup.first_player, app.notice);
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().title("Setup").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_practice_setup(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let text = format!(
        "Practice against intelligence\n\nHuman side: {:?} (s)\nPolicy level: {} (l)\nDecision budget: {} (b)\nFirst turn: {:?} (f)\n\nEnter: deploy\nEsc: quit\n\n{}",
        app.human_side,
        level_name(app.intelligence_level),
        app.candidate_budget,
        app.setup.first_player,
        app.notice
    );
    frame.render_widget(
        Paragraph::new(text)
            .block(
                Block::default()
                    .title("Practice setup")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_demo_setup(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let text = format!(
        "Watch two agents play\n\nWhite level: {} (w)\nBlack level: {} (k)\nDecision budget: {} (b)\nFirst turn: {:?} (f)\n\nEnter: start demo\nEsc: quit\n\n{}",
        level_name(app.white_level),
        level_name(app.black_level),
        app.candidate_budget,
        app.setup.first_player,
        app.notice
    );
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().title("Demo setup").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_deployment(frame: &mut Frame<'_>, app: &App, player: Player, area: ratatui::layout::Rect) {
    let split = board_and_sidebar_areas(area);
    let army = &app.setup.deployments[player_index(player)];
    let preview = app.smart_candidate.as_ref().map(candidate_deployment);
    let visible_army = preview.as_deref().unwrap_or(army);
    let board_pieces = board_pieces(player, visible_army);
    let board = board_lines(None, &app.cursor, None, None, &board_pieces);
    frame.render_widget(
        Paragraph::new(board).block(
            Block::default()
                .title(format!("{player:?} deployment — private"))
                .borders(Borders::ALL),
        ),
        split[0],
    );
    let next = if app.smart_candidate.is_some() {
        "Smart candidate ready".into()
    } else {
        ROSTER
            .get(army.len())
            .map(|piece| format!("Next piece\n\n{piece:?}"))
            .unwrap_or_else(|| "Deployment complete".into())
    };
    let room = app
        .room_code
        .as_deref()
        .map(|code| format!("\n\nRoom code: {code}"))
        .unwrap_or_default();
    let preview_text = if let Some(candidate) = &app.smart_candidate {
        format!(
            "\n\nSmart candidate {}\na accept · n reroll\nx discard preview",
            candidate.ordinal + 1
        )
    } else if app.practice_settings.is_some() {
        "\n\np preview smart deployment\nr randomize remaining".into()
    } else {
        "\n\nr randomize remaining".into()
    };
    let placed = if app.smart_candidate.is_some() {
        ROSTER.len()
    } else {
        army.len()
    };
    let info = format!("{next}\n\nPlaced: {placed}/21\n\nEmpty squares: {}{room}{preview_text}\n\nClick a home square or use arrows + Enter to place.", 21usize.saturating_sub(placed));
    frame.render_widget(
        Paragraph::new(info)
            .block(Block::default().title("Deployment").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        split[1],
    );
}

fn draw_demo(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let Some(autoplay) = app.autoplay.as_ref() else {
        return;
    };
    let demo = autoplay.demo_display_frame();
    let pieces: Vec<_> = demo
        .pieces
        .iter()
        .map(|piece| BoardPiece {
            owner: piece.owner,
            piece: piece.rank,
            position: piece.position,
        })
        .collect();
    let split = board_and_sidebar_areas(area);
    let board = board_lines(None, &app.cursor, None, None, &pieces);
    frame.render_widget(
        Paragraph::new(board).block(
            Block::default()
                .title("Local demo — both armies' ranks visible")
                .borders(Borders::ALL),
        ),
        split[0],
    );
    let turn = match &demo.state {
        ViewGameState::InProgress { turn, .. } => format!("{turn:?} agent to move"),
        ViewGameState::Finished(reason) => format!("Game over\n{reason:?}"),
        ViewGameState::Setup => "Setting up".into(),
    };
    let last_action = demo.last_transition.as_ref().map_or_else(
        || "No moves yet.".into(),
        |transition| {
            let actor = match transition.action {
                GameAction::Move { player, .. } => format!("{player:?}"),
                _ => "Agent".into(),
            };
            let challenge = transition
                .challenge
                .map_or_else(|| "no challenge".into(), |result| format!("{result:?}"));
            format!("Last move: {actor} · {challenge}")
        },
    );
    let playback = if app.autoplay_running {
        "p pause · x stop"
    } else {
        "p play · s step · x stop"
    };
    let info = format!(
        "White: {}\nBlack: {}\nBudget: {}\n\n{turn}\n\nSteps: {} / 500\n\n{playback}\n\n{last_action}\n\n{}",
        level_name(app.white_level),
        level_name(app.black_level),
        app.candidate_budget,
        app.autoplay_steps,
        app.notice
    );
    frame.render_widget(
        Paragraph::new(info)
            .block(
                Block::default()
                    .title("Two-agent demo")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true }),
        split[1],
    );
}

fn draw_handoff(frame: &mut Frame<'_>, player: Player, notice: &str, area: ratatui::layout::Rect) {
    let message = format!("{notice}\n\nThe board is covered until the next player is ready.\n\nPress Enter to reveal your view.");
    frame.render_widget(
        Paragraph::new(message)
            .block(
                Block::default()
                    .title(format!("Pass to {player:?}"))
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_game(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let split = board_and_sidebar_areas(area);
    let Some(view) = app.current_view() else {
        return;
    };
    let cells: Vec<_> = view
        .pieces
        .iter()
        .map(|item| BoardPiece {
            owner: item.owner,
            position: item.position,
            piece: match item.piece {
                MaskedPiece::Visible(rank) => rank,
                MaskedPiece::Hidden { .. } => Piece::Private,
            },
        })
        .collect();
    let board = board_lines(
        Some(&view),
        &app.cursor,
        app.selected,
        app.drag_from,
        &cells,
    );
    frame.render_widget(
        Paragraph::new(board).block(
            Block::default()
                .title("Board — rows 0–7, files A–I")
                .borders(Borders::ALL),
        ),
        split[0],
    );
    let mut status = match &view.state {
        ViewGameState::InProgress { turn, pending_draw } => format!(
            "Turn\n\n{turn:?}\n\nYou see as\n\n{:?}\n\n{}{}",
            view.viewer,
            if pending_draw.is_some() {
                "Draw offered\n\ny accept  n reject\nr resign"
            } else {
                "d offer draw  r resign"
            },
            if app.selected.is_some() {
                "\n\nPiece selected"
            } else {
                ""
            }
        ),
        ViewGameState::Finished(reason) => format!("Game over\n\n{reason:?}"),
        ViewGameState::Setup => "Waiting for setup".into(),
    };
    if let Some(settings) = app.practice_settings {
        status.push_str(&format!(
            "\n\n{} intelligence · budget {}",
            level_name(settings.level),
            settings.budget.limit()
        ));
    }
    if app.confirm_resignation {
        status.push_str("\n\nResign? y confirm  n cancel");
    }
    frame.render_widget(
        Paragraph::new(status)
            .block(Block::default().title("Match").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        split[1],
    );
}

fn board_lines(
    view: Option<&PlayerView>,
    cursor: &Position,
    selected: Option<Position>,
    drag_from: Option<Position>,
    pieces: &[BoardPiece],
) -> Vec<Line<'static>> {
    let mut header = vec![Span::raw("      ")];
    header.extend((b'A'..=b'I').map(|file| Span::raw(format!("{:^5}", file as char))));
    let mut lines = vec![Line::from(header)];
    for row in (0..8).rev() {
        let mut spans = vec![Span::styled(
            format!("{row:^6}"),
            Style::default().fg(Color::Yellow),
        )];
        for col in 0..9 {
            let position = Position { row, col };
            let board_piece = pieces.iter().find(|piece| piece.position == position);
            let text = board_piece
                .map(|piece| piece_label(view, *piece))
                .unwrap_or_else(|| "  ·  ".into());
            let owner_color = board_piece.map(|piece| player_color(piece.owner));
            let focused = *cursor == position;
            let is_selected = selected == Some(position);
            let is_legal_drop = drag_from.is_some_and(|from| {
                view.is_some_and(|view| is_legal_move_destination(view, from, position))
            });
            let is_hovered_drop = drag_from.is_some_and(|from| focused && from != position);
            let color = if is_hovered_drop || focused {
                Color::Black
            } else if is_legal_drop {
                Color::White
            } else if is_selected {
                Color::Yellow
            } else {
                owner_color.unwrap_or(Color::White)
            };
            let bg = if is_hovered_drop && is_legal_drop {
                Color::Rgb(130, 235, 130)
            } else if is_hovered_drop {
                Color::Rgb(150, 65, 55)
            } else if is_legal_drop {
                Color::Rgb(35, 105, 60)
            } else if focused {
                Color::Yellow
            } else if (row + col) % 2 == 0 {
                Color::Rgb(68, 62, 52)
            } else {
                Color::Rgb(44, 42, 38)
            };
            spans.push(Span::styled(
                format!("{text:^5}"),
                Style::default().fg(color).bg(bg).add_modifier(
                    if is_selected || is_legal_drop || is_hovered_drop {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    },
                ),
            ));
        }
        lines.push(Line::from(spans));
    }
    let mut footer = vec![Span::raw("      ")];
    footer.extend((b'A'..=b'I').map(|file| Span::raw(format!("{:^5}", file as char))));
    lines.push(Line::from(footer));
    lines
}

fn player_color(player: Player) -> Color {
    match player {
        Player::White => Color::White,
        Player::Black => Color::Cyan,
    }
}

fn board_pieces(player: Player, pieces: &[DeploymentPiece]) -> Vec<BoardPiece> {
    pieces
        .iter()
        .map(|piece| BoardPiece {
            owner: player,
            piece: piece.piece,
            position: piece.position,
        })
        .collect()
}

fn screen_areas(area: Rect) -> [Rect; 3] {
    let areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);
    [areas[0], areas[1], areas[2]]
}

fn main_area(area: Rect) -> Rect {
    screen_areas(area)[1]
}

fn board_and_sidebar_areas(area: Rect) -> [Rect; 2] {
    let areas = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(72), Constraint::Percentage(28)])
        .split(area);
    [areas[0], areas[1]]
}

fn board_position(area: Rect, column: u16, row: u16) -> Option<Position> {
    const LABEL_WIDTH: u16 = 6;
    const CELL_WIDTH: u16 = 5;
    const BOARD_COLUMNS: u16 = 9;

    if area.width < LABEL_WIDTH + CELL_WIDTH * BOARD_COLUMNS + 2 {
        return None;
    }
    let board_column = column.checked_sub(area.x + 1 + LABEL_WIDTH)?;
    let board_row = row.checked_sub(area.y + 2)?;
    if board_column >= CELL_WIDTH * BOARD_COLUMNS || board_row >= 8 {
        return None;
    }
    Some(Position {
        row: (7 - board_row) as u8,
        col: (board_column / CELL_WIDTH) as u8,
    })
}

fn piece_label(view: Option<&PlayerView>, piece: BoardPiece) -> String {
    let rank = view
        .and_then(|view| {
            view.pieces
                .iter()
                .find(|item| item.position == piece.position)
        })
        .map(|item| match item.piece {
            MaskedPiece::Visible(rank) => piece_abbreviation_text(rank),
            MaskedPiece::Hidden { .. } => "??".into(),
        })
        .unwrap_or_else(|| piece_abbreviation_text(piece.piece));
    let owner = match piece.owner {
        Player::White => 'W',
        Player::Black => 'B',
    };
    format!("{owner}:{rank}")
}

fn piece_abbreviation_text(piece: Piece) -> String {
    match piece {
        Piece::General5Star => "G5".into(),
        Piece::General4Star => "G4".into(),
        Piece::General3Star => "G3".into(),
        Piece::General2Star => "G2".into(),
        Piece::General1Star => "G1".into(),
        Piece::Colonel => "COL".into(),
        Piece::LtColonel => "LTC".into(),
        Piece::Major => "MAJ".into(),
        Piece::Captain => "CPT".into(),
        Piece::FirstLieutenant => "1LT".into(),
        Piece::SecondLieutenant => "2LT".into(),
        Piece::Sergeant => "SGT".into(),
        Piece::Private => "PVT".into(),
        Piece::Spy => "SPY".into(),
        Piece::Flag => "FLG".into(),
    }
}

fn player_index(player: Player) -> usize {
    usize::from(player == Player::Black)
}
fn home_start(player: Player) -> Position {
    Position {
        row: if player == Player::White { 0 } else { 5 },
        col: 0,
    }
}
fn home_end(player: Player) -> u8 {
    if player == Player::White {
        2
    } else {
        7
    }
}

fn cycle_level(level: IntelligenceLevel) -> IntelligenceLevel {
    match level {
        IntelligenceLevel::Practice => IntelligenceLevel::Standard,
        IntelligenceLevel::Standard => IntelligenceLevel::Strong,
        IntelligenceLevel::Strong => IntelligenceLevel::Practice,
    }
}

fn level_name(level: IntelligenceLevel) -> &'static str {
    match level {
        IntelligenceLevel::Practice => "Practice",
        IntelligenceLevel::Standard => "Standard",
        IntelligenceLevel::Strong => "Strong",
    }
}

fn cycle_budget(budget: usize) -> usize {
    match budget {
        1 => 32,
        32 => 128,
        _ => 1,
    }
}

fn candidate_deployment(candidate: &DeploymentCandidate) -> Vec<DeploymentPiece> {
    candidate
        .placements
        .iter()
        .map(|placement| DeploymentPiece {
            piece: placement.piece,
            position: placement.position,
        })
        .collect()
}

fn placed_pieces(player: Player, deployment: Vec<DeploymentPiece>) -> Vec<PlacedPiece> {
    let start_id = if player == Player::White { 1 } else { 1001 };
    deployment
        .into_iter()
        .enumerate()
        .map(|(index, piece)| PlacedPiece {
            id: PieceId(start_id + index as u32),
            owner: player,
            piece: piece.piece,
            position: piece.position,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    fn deployment(player: Player) -> Vec<DeploymentPiece> {
        ROSTER
            .iter()
            .enumerate()
            .map(|(index, piece)| DeploymentPiece {
                piece: *piece,
                position: Position {
                    row: (if player == Player::White { 0 } else { 5 }) + (index / 7) as u8,
                    col: (index % 7) as u8,
                },
            })
            .collect()
    }

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: crossterm::event::KeyModifiers::NONE,
        }
    }

    #[test]
    fn practice_setup_starts_black_against_selected_tier_with_a_redacted_view() {
        let mut app = App::new();
        app.handle(KeyCode::Char('i'));
        app.handle(KeyCode::Char('s'));
        app.handle(KeyCode::Char('l'));
        app.handle(KeyCode::Char('b'));
        assert_eq!(app.screen, Screen::PracticeSetup);
        assert_eq!(app.human_side, Player::Black);
        assert_eq!(app.intelligence_level, IntelligenceLevel::Standard);
        assert_eq!(app.candidate_budget, 128);

        app.handle(KeyCode::Enter);
        assert_eq!(app.screen, Screen::Deploy(Player::Black));
        app.handle(KeyCode::Char('r'));
        assert_eq!(app.screen, Screen::Playing);
        let view = app.current_view().expect("Black practice view");
        assert_eq!(view.viewer, Player::Black);
        assert!(view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::White)
            .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
        assert!(app.network.is_none());
        assert!(app.practice.is_some());

        let legal_move = view.pieces.iter().find_map(|piece| {
            if piece.owner != Player::Black {
                return None;
            }
            view.legal_move_destinations(piece.position)
                .first()
                .map(|destination| (piece.position, destination.position))
        });
        let (from, to) = legal_move.expect("human has a legal move");
        app.send_command(ClientCommand::Move { from, to });
        let after = app.current_view().expect("Black view after agent reply");
        assert_eq!(after.viewer, Player::Black);
        assert!(after
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::White)
            .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
        assert_eq!(app.screen, Screen::Playing);
        assert_eq!(app.notice, "Intelligence moved.");
    }

    #[test]
    fn every_practice_level_starts_for_both_human_sides() {
        for level in [
            IntelligenceLevel::Practice,
            IntelligenceLevel::Standard,
            IntelligenceLevel::Strong,
        ] {
            for human in [Player::White, Player::Black] {
                let mut app = App::new();
                app.human_side = human;
                app.intelligence_level = level;
                app.start_practice();
                app.setup.deployments[player_index(human)] = deployment(human);
                app.deployment_completed(human);

                assert_eq!(app.screen, Screen::Playing);
                assert_eq!(
                    app.practice_settings.map(|settings| settings.level),
                    Some(level)
                );
                let view = app.current_view().expect("human player view");
                assert_eq!(view.viewer, human);
                assert!(view
                    .pieces
                    .iter()
                    .filter(|piece| piece.owner == human.opponent())
                    .all(|piece| matches!(piece.piece, MaskedPiece::Hidden { .. })));
            }
        }
    }

    #[test]
    fn smart_deployment_preview_reroll_and_discard_preserve_manual_placements() {
        let mut app = App::new();
        app.handle(KeyCode::Char('i'));
        app.handle(KeyCode::Enter);
        app.handle(KeyCode::Enter);
        let manual = app.setup.deployments[0].clone();
        assert_eq!(manual.len(), 1);

        app.handle(KeyCode::Char('p'));
        let first = app.smart_candidate.as_ref().expect("first candidate");
        assert_eq!(first.placements.len(), ROSTER.len());
        assert!(first.placements.iter().any(|placement| {
            placement.piece == manual[0].piece && placement.position == manual[0].position
        }));

        app.handle(KeyCode::Char('n'));
        let second = app.smart_candidate.as_ref().expect("rerolled candidate");
        assert_eq!(second.ordinal, 1);
        assert!(second.placements.iter().any(|placement| {
            placement.piece == manual[0].piece && placement.position == manual[0].position
        }));
        assert_eq!(app.setup.deployments[0], manual);

        app.handle(KeyCode::Char('x'));
        assert!(app.smart_candidate.is_none());
        assert_eq!(app.setup.deployments[0], manual);

        app.handle(KeyCode::Char('p'));
        app.handle(KeyCode::Char('a'));
        assert_eq!(app.setup.deployments[0].len(), ROSTER.len());
        assert_eq!(app.screen, Screen::Playing);
    }

    #[test]
    fn autoplay_is_reproducible_shows_both_armies_and_has_a_nonterminal_step_limit() {
        let mut first = App::new();
        first.handle(KeyCode::Char('a'));
        first.handle(KeyCode::Char('w'));
        first.handle(KeyCode::Char('k'));
        first.handle(KeyCode::Enter);
        let mut second = App::new();
        second.handle(KeyCode::Char('a'));
        second.handle(KeyCode::Char('w'));
        second.handle(KeyCode::Char('k'));
        second.handle(KeyCode::Enter);
        assert_eq!(first.screen, Screen::Demo);
        let initial = first
            .autoplay
            .as_ref()
            .expect("first demo")
            .demo_display_frame();
        let same_initial = second
            .autoplay
            .as_ref()
            .expect("second demo")
            .demo_display_frame();
        assert_eq!(initial, same_initial);
        assert_eq!(initial.pieces.len(), 42);
        assert!(initial
            .pieces
            .iter()
            .any(|piece| piece.owner == Player::White && piece.rank == Piece::Flag));
        assert!(initial
            .pieces
            .iter()
            .any(|piece| piece.owner == Player::Black && piece.rank == Piece::Flag));

        first.handle(KeyCode::Char('s'));
        second.handle(KeyCode::Char('s'));
        assert_eq!(first.autoplay_steps, 1);
        assert_eq!(
            first
                .autoplay
                .as_ref()
                .expect("stepped demo")
                .demo_display_frame(),
            second
                .autoplay
                .as_ref()
                .expect("second stepped demo")
                .demo_display_frame()
        );

        first.autoplay_steps = 500;
        first.handle(KeyCode::Char('s'));
        let capped = first
            .autoplay
            .as_ref()
            .expect("demo remains available")
            .demo_display_frame();
        assert!(matches!(capped.state, ViewGameState::InProgress { .. }));
        assert!(first.notice.contains("Presentation limit"));
        assert!(!first.autoplay_running);
        first.handle(KeyCode::Char('x'));
        assert_eq!(first.screen, Screen::FirstTurn);
        assert!(first.autoplay.is_none());
    }

    #[test]
    fn demo_renders_at_narrow_and_wide_terminal_sizes() {
        for (width, height) in [(80, 24), (120, 40)] {
            let mut app = App::new();
            app.start_autoplay();
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).expect("test terminal");
            terminal
                .draw(|frame| draw(frame, &app))
                .expect("demo renders");
            let content = terminal
                .backend()
                .buffer()
                .content()
                .iter()
                .map(|cell| cell.symbol())
                .collect::<String>();

            assert!(content.contains("Local demo"));
            assert!(content.contains("Two-agent demo"));
            assert!(content.contains("Steps: 0 / 500"));
        }
    }

    #[test]
    fn board_mouse_coordinates_map_to_fixed_cells() {
        let area = Rect::new(10, 4, 53, 12);
        assert_eq!(
            board_position(area, 17, 6),
            Some(Position { row: 7, col: 0 })
        );
        assert_eq!(
            board_position(area, 61, 13),
            Some(Position { row: 0, col: 8 })
        );
        assert_eq!(board_position(area, 16, 6), None);
        assert_eq!(board_position(area, 17, 5), None);
        assert_eq!(board_position(Rect::new(0, 0, 52, 12), 7, 2), None);
    }

    #[test]
    fn mouse_click_places_a_deployment_piece_and_wheel_moves_cursor() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        let area = Rect::new(0, 0, 100, 40);
        let board = board_and_sidebar_areas(main_area(area))[0];
        let column = board.x + 7;
        let row = board.y + 9;

        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), column, row),
            area,
        );

        assert_eq!(app.setup.deployments[0].len(), 1);
        assert_eq!(
            app.setup.deployments[0][0].position,
            Position { row: 0, col: 0 }
        );

        app.handle_mouse(mouse(MouseEventKind::ScrollUp, 0, 0), area);
        assert_eq!(app.cursor, Position { row: 1, col: 0 });
    }

    #[test]
    fn mouse_click_selects_and_moves_a_piece() {
        let mut app = App::new();
        app.session = Some(
            ClientSession::hot_seat(
                deployment(Player::White),
                deployment(Player::Black),
                Player::White,
            )
            .expect("valid test deployments"),
        );
        app.screen = Screen::Playing;

        let area = Rect::new(0, 0, 100, 40);
        let board = board_and_sidebar_areas(main_area(area))[0];
        let click = |position: Position| {
            let column = board.x + 7 + u16::from(position.col) * 5 + 2;
            let row = board.y + 2 + u16::from(7 - position.row);
            mouse(MouseEventKind::Down(MouseButton::Left), column, row)
        };

        let source = click(Position { row: 1, col: 6 });
        app.handle_mouse(source, area);
        assert_eq!(app.selected, Some(Position { row: 1, col: 6 }));
        app.handle_mouse(
            mouse(
                MouseEventKind::Up(MouseButton::Left),
                source.column,
                source.row,
            ),
            area,
        );
        app.handle_mouse(click(Position { row: 1, col: 7 }), area);
        assert_eq!(app.screen, Screen::Handoff(Player::Black, false));
    }

    #[test]
    fn dragging_a_piece_moves_it_on_release_over_a_square() {
        let mut app = App::new();
        app.session = Some(
            ClientSession::hot_seat(
                deployment(Player::White),
                deployment(Player::Black),
                Player::White,
            )
            .expect("valid test deployments"),
        );
        app.screen = Screen::Playing;

        let area = Rect::new(0, 0, 100, 40);
        let board = board_and_sidebar_areas(main_area(area))[0];
        let mouse_at = |kind, position: Position| {
            let column = board.x + 7 + u16::from(position.col) * 5 + 2;
            let row = board.y + 2 + u16::from(7 - position.row);
            mouse(kind, column, row)
        };
        let from = Position { row: 1, col: 6 };
        let to = Position { row: 1, col: 7 };

        app.handle_mouse(
            mouse_at(MouseEventKind::Down(MouseButton::Left), from),
            area,
        );
        assert_eq!(app.drag_from, Some(from));
        app.handle_mouse(mouse_at(MouseEventKind::Drag(MouseButton::Left), to), area);
        assert_eq!(app.cursor, to);
        app.handle_mouse(mouse_at(MouseEventKind::Up(MouseButton::Left), to), area);

        assert_eq!(app.drag_from, None);
        assert_eq!(app.screen, Screen::Handoff(Player::Black, false));
        let view = app.session.as_ref().and_then(ClientSession::view).unwrap();
        assert!(view.pieces.iter().any(|piece| piece.position == to));
    }

    #[test]
    fn drag_board_highlights_legal_and_hovered_destinations_differently() {
        let session = ClientSession::hot_seat(
            deployment(Player::White),
            deployment(Player::Black),
            Player::White,
        )
        .expect("valid test deployments");
        let view = session.view().expect("active player view");
        let from = Position { row: 1, col: 6 };
        let legal = Position { row: 1, col: 7 };
        let pieces = [];
        let cursor_elsewhere = Position { row: 0, col: 8 };
        let legal_lines = board_lines(
            Some(view),
            &cursor_elsewhere,
            Some(from),
            Some(from),
            &pieces,
        );
        let hovered_lines = board_lines(Some(view), &legal, Some(from), Some(from), &pieces);
        let line = 1 + usize::from(7 - legal.row);
        let cell = 1 + usize::from(legal.col);

        assert_eq!(
            legal_lines[line].spans[cell].style.bg,
            Some(Color::Rgb(35, 105, 60))
        );
        assert_eq!(
            hovered_lines[line].spans[cell].style.bg,
            Some(Color::Rgb(130, 235, 130))
        );
    }

    #[test]
    fn board_piece_owner_is_visible_in_label_and_color() {
        let pieces = [
            BoardPiece {
                owner: Player::White,
                piece: Piece::General5Star,
                position: Position { row: 7, col: 0 },
            },
            BoardPiece {
                owner: Player::Black,
                piece: Piece::Colonel,
                position: Position { row: 7, col: 1 },
            },
        ];
        let lines = board_lines(None, &Position { row: 0, col: 8 }, None, None, &pieces);
        let row = &lines[1];

        assert_eq!(row.spans[1].content.trim(), "W:G5");
        assert_eq!(row.spans[1].style.fg, Some(Color::White));
        assert_eq!(row.spans[2].content.trim(), "B:COL");
        assert_eq!(row.spans[2].style.fg, Some(Color::Cyan));
    }

    #[test]
    fn hidden_piece_owner_marker_does_not_reveal_rank() {
        let view = PlayerView {
            version: 1,
            viewer: Player::White,
            state: ViewGameState::Setup,
            pieces: vec![gotg_protocol::ViewPiece {
                id: PieceId(1001),
                owner: Player::Black,
                piece: MaskedPiece::Hidden { id: PieceId(1001) },
                position: Position { row: 7, col: 0 },
            }],
        };
        let pieces = [BoardPiece {
            owner: Player::Black,
            piece: Piece::General5Star,
            position: Position { row: 7, col: 0 },
        }];
        let lines = board_lines(
            Some(&view),
            &Position { row: 0, col: 8 },
            None,
            None,
            &pieces,
        );

        assert_eq!(lines[1].spans[1].content.trim(), "B:??");
    }

    #[test]
    fn deployment_places_twenty_one_unique_home_squares_before_handoff() {
        let mut app = App::new();
        app.handle(KeyCode::Enter);
        while app.setup.deployments[0].len() < ROSTER.len() {
            if app.setup.deployments[0]
                .iter()
                .any(|piece| piece.position == app.cursor)
            {
                if app.cursor.col < 8 {
                    app.handle(KeyCode::Right);
                } else {
                    app.handle(KeyCode::Up);
                    app.cursor.col = 0;
                }
            } else {
                app.handle(KeyCode::Enter);
                if app.setup.deployments[0].len() < ROSTER.len() {
                    if app.cursor.col < 8 {
                        app.handle(KeyCode::Right);
                    } else {
                        app.handle(KeyCode::Up);
                        app.cursor.col = 0;
                    }
                }
            }
        }
        assert_eq!(app.screen, Screen::Handoff(Player::Black, true));
        assert!(app.setup.deployments[0]
            .iter()
            .all(|piece| (0..=2).contains(&piece.position.row)));
        app.handle(KeyCode::Enter);
        assert_eq!(app.screen, Screen::Deploy(Player::Black));
    }

    #[test]
    fn completed_deployments_start_a_private_first_turn_handoff() {
        let mut app = App::new();
        app.setup.deployments = [deployment(Player::White), deployment(Player::Black)];
        app.screen = Screen::Handoff(Player::White, true);
        app.handle(KeyCode::Enter);
        assert!(app.session.is_some());
        assert_eq!(app.screen, Screen::Handoff(Player::White, false));
        app.handle(KeyCode::Enter);
        assert_eq!(app.screen, Screen::Playing);
    }

    #[test]
    fn resignation_requires_confirmation_and_can_be_cancelled() {
        let mut app = App::new();
        app.session = Some(
            ClientSession::hot_seat(
                deployment(Player::White),
                deployment(Player::Black),
                Player::White,
            )
            .expect("valid setup"),
        );
        app.screen = Screen::Playing;

        app.handle(KeyCode::Char('r'));
        assert!(app.confirm_resignation);
        app.handle(KeyCode::Char('n'));
        assert!(!app.confirm_resignation);
        assert_eq!(
            app.session.as_ref().map(ClientSession::status),
            Some(ClientStatus::InProgress)
        );

        app.handle(KeyCode::Char('r'));
        app.handle(KeyCode::Char('y'));
        assert_eq!(app.screen, Screen::Finished);
        assert_eq!(
            app.session.as_ref().map(ClientSession::status),
            Some(ClientStatus::Finished)
        );
    }

    #[test]
    fn hotseat_view_keeps_enemy_piece_ranks_masked() {
        let session = ClientSession::hot_seat(
            deployment(Player::White),
            deployment(Player::Black),
            Player::White,
        )
        .expect("valid setup");
        let view = session.view().expect("white view");
        let enemy_piece = view
            .pieces
            .iter()
            .find(|piece| piece.owner == Player::Black)
            .expect("enemy piece");
        assert_eq!(
            piece_label(
                Some(view),
                BoardPiece {
                    owner: enemy_piece.owner,
                    piece: Piece::Private,
                    position: enemy_piece.position,
                }
            ),
            "B:??"
        );
    }
}
