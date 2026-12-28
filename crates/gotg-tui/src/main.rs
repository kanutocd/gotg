use crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, MouseButton,
    MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use gotg_client::local_play::{
    self, AutoplaySession, CandidateBudget, DemoSetup, IntelligenceLevel, LocalMatchError,
    PracticeMatch, SmartDeploymentError, AUTOPLAY_STEP_LIMIT,
};
use gotg_client::{
    is_legal_move_destination, ClientConfig, ClientSession, ClientStartupMode, ClientStatus,
    DeploymentDraft, DeploymentDraftError, HotSeatSetup,
};
use gotg_core::{GameAction, ROSTER};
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
    deployment_drafts: [DeploymentDraft; 2],
    session: Option<ClientSession>,
    cursor: Position,
    selected: Option<Position>,
    drag_from: Option<Position>,
    confirm_resignation: bool,
    deployment_confirmation: Option<DeploymentConfirmation>,
    notice: String,
    network: Option<gotg_client::NetworkConnection>,
    network_player: Option<Player>,
    room_code: Option<String>,
    config: ClientConfig,
    practice_settings: Option<PracticeSettings>,
    practice: Option<PracticeMatch>,
    autoplay: Option<AutoplaySession>,
    human_side: Player,
    intelligence_level: IntelligenceLevel,
    white_level: IntelligenceLevel,
    black_level: IntelligenceLevel,
    candidate_budget: usize,
    smart_ordinal: u64,
    autoplay_running: bool,
    demo_setup: Option<DemoSetup>,
}

#[derive(Clone, Copy)]
struct PracticeSettings {
    human: Player,
    level: IntelligenceLevel,
    budget: CandidateBudget,
}

#[derive(Clone, Copy)]
enum DeploymentConfirmation {
    Remove(Player, Position),
    Discard(Player),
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
            deployment_drafts: [
                DeploymentDraft::new(Player::White),
                DeploymentDraft::new(Player::Black),
            ],
            session: None,
            cursor: Position { row: 1, col: 4 },
            selected: None,
            drag_from: None,
            confirm_resignation: false,
            deployment_confirmation: None,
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
            smart_ordinal: 0,
            autoplay_running: false,
            demo_setup: None,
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
        if let Some(action) = self.deployment_confirmation {
            match key {
                KeyCode::Char('y') | KeyCode::Enter => {
                    self.deployment_confirmation = None;
                    match action {
                        DeploymentConfirmation::Remove(player, position) => {
                            match self.deployment_drafts[player_index(player)]
                                .remove_piece(position)
                            {
                                Ok(removed) => {
                                    self.selected = None;
                                    self.notice = format!(
                                        "Removed {:?}; it is back in the roster.",
                                        removed.piece
                                    )
                                }
                                Err(error) => {
                                    self.notice = format!("Could not remove piece: {error}")
                                }
                            }
                        }
                        DeploymentConfirmation::Discard(player) => {
                            self.deployment_drafts[player_index(player)] =
                                DeploymentDraft::new(player);
                            self.selected = None;
                            self.notice = "Deployment draft discarded.".into();
                        }
                    }
                }
                KeyCode::Char('n') | KeyCode::Esc => {
                    self.deployment_confirmation = None;
                    self.notice = "Deployment change cancelled.".into();
                }
                _ => {}
            }
            return true;
        }
        if key == KeyCode::Esc {
            if let Screen::Deploy(_) = self.screen {
                if self.selected.take().is_some() {
                    self.notice = "Piece deselected.".into();
                    return true;
                }
            }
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
                        "Deployment draft open. Complete it, then finalize with f.".into();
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
                        self.deployment_drafts[1] = DeploymentDraft::new(Player::Black);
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
        self.deployment_drafts = [
            DeploymentDraft::new(Player::White),
            DeploymentDraft::new(Player::Black),
        ];
        self.session = None;
        self.network = None;
        self.practice = None;
        self.autoplay = None;
        self.practice_settings = Some(PracticeSettings {
            human: self.human_side,
            level: self.intelligence_level,
            budget,
        });
        self.smart_ordinal = 0;
        self.selected = None;
        self.cursor = home_start(self.human_side);
        self.screen = Screen::Deploy(self.human_side);
        self.notice = format!(
            "Deploy {:?} for {} intelligence. p Smart · r Random · f finalize.",
            self.human_side,
            level_name(self.intelligence_level)
        );
    }

    fn start_autoplay(&mut self) {
        let Some(budget) = CandidateBudget::new(self.candidate_budget) else {
            self.notice = "Choose a valid finite decision budget.".into();
            return;
        };
        let demo_setup = DemoSetup::new(
            self.setup.first_player,
            [0xD3A0, 0xD3A1],
            [self.white_level, self.black_level],
            budget,
        );
        match demo_setup.session() {
            Ok(autoplay) => {
                self.practice_settings = None;
                self.practice = None;
                self.session = None;
                self.network = None;
                self.autoplay = Some(autoplay);
                self.demo_setup = Some(demo_setup);
                self.autoplay_running = false;
                self.screen = Screen::Demo;
                self.notice =
                    "Choose both formations: w/W White, k/K Black (next/previous). Enter starts."
                        .into();
            }
            Err(LocalMatchError::Deployment { player, error }) => {
                self.notice = format!("Could not generate {player:?}'s deployment: {error}")
            }
            Err(error) => self.notice = format!("Could not start local demo: {error}"),
        }
    }

    fn change_demo_candidate(&mut self, change: fn(&mut DemoSetup, Player), player: Player) {
        let Some(mut demo_setup) = self.demo_setup else {
            return;
        };
        change(&mut demo_setup, player);
        match demo_setup.session() {
            Ok(autoplay) => {
                self.autoplay = Some(autoplay);
                self.demo_setup = Some(demo_setup);
            }
            Err(error) => self.notice = format!("Could not change the formation: {error}"),
        }
    }

    fn handle_demo(&mut self, key: KeyCode) {
        if self.demo_setup.is_some() {
            match key {
                KeyCode::Char('w') => {
                    self.change_demo_candidate(DemoSetup::next_candidate, Player::White)
                }
                KeyCode::Char('W') => {
                    self.change_demo_candidate(DemoSetup::previous_candidate, Player::White)
                }
                KeyCode::Char('k') => {
                    self.change_demo_candidate(DemoSetup::next_candidate, Player::Black)
                }
                KeyCode::Char('K') => {
                    self.change_demo_candidate(DemoSetup::previous_candidate, Player::Black)
                }
                KeyCode::Enter => {
                    self.demo_setup = None;
                    self.autoplay_running = true;
                    self.notice = "Demo playing. p pause · x stop.".into();
                }
                KeyCode::Char('x') => {
                    self.demo_setup = None;
                    self.autoplay = None;
                    self.screen = Screen::FirstTurn;
                    self.notice = "Demo stopped.".into();
                }
                _ => {}
            }
            return;
        }
        match key {
            KeyCode::Char('p') => {
                let finished = self.autoplay.as_ref().is_some_and(|autoplay| {
                    matches!(
                        autoplay.demo_display_frame().state,
                        ViewGameState::Finished(_)
                    )
                });
                let capped = self
                    .autoplay
                    .as_ref()
                    .is_some_and(AutoplaySession::at_step_limit);
                if !finished && !capped {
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
        if self.demo_setup.is_some() {
            return;
        }
        let Some(autoplay) = self.autoplay.as_mut() else {
            return;
        };
        let limit_notice = format!(
            "Demo stopped at {AUTOPLAY_STEP_LIMIT} steps. Presentation limit; the game is not finished."
        );
        match autoplay.step() {
            None => {
                self.autoplay_running = false;
                self.notice = limit_notice;
            }
            Some(Ok(step)) => {
                if let ViewGameState::Finished(reason) = step.frame.state {
                    self.autoplay_running = false;
                    self.notice = format!("Demo game over: {reason:?}");
                } else if autoplay.at_step_limit() {
                    self.autoplay_running = false;
                    self.notice = limit_notice;
                } else {
                    self.notice = format!("Step {}: {:?} moved.", autoplay.steps(), step.actor);
                }
            }
            Some(Err(error)) => {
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
        match key {
            KeyCode::Char('p') => self.apply_smart_deployment(player, false),
            KeyCode::Char('n') => self.apply_smart_deployment(player, true),
            KeyCode::Char('r') => {
                let draft = &mut self.deployment_drafts[player_index(player)];
                draft.fill_randomly();
                self.notice = format!(
                    "Random completion updated the draft: {}/21 placed. Press f to finalize.",
                    draft.pieces().len()
                );
            }
            KeyCode::Char('x') => {
                self.deployment_confirmation = Some(DeploymentConfirmation::Discard(player));
                self.notice = "Discard the entire deployment draft? y confirm · n cancel".into();
            }
            KeyCode::Char('d') => {
                if let Some(position) = self.selected {
                    self.deployment_confirmation =
                        Some(DeploymentConfirmation::Remove(player, position));
                    self.notice = "Remove this piece from the draft? y confirm · n cancel".into();
                } else {
                    self.notice = "Select a placed piece, then press d to remove it.".into();
                }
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
                let draft = &mut self.deployment_drafts[player_index(player)];
                if let Some(from) = self.selected.take() {
                    if from == self.cursor {
                        self.notice = "Piece deselected.".into();
                    } else {
                        match draft.move_piece(from, self.cursor) {
                            Ok(()) => {
                                self.notice =
                                    "Piece moved; manual adjustment is protected from rerolls."
                                        .into()
                            }
                            Err(error) => {
                                self.selected = Some(from);
                                self.notice = format!("Could not move piece: {error}");
                            }
                        }
                    }
                    return;
                }
                if draft
                    .pieces()
                    .iter()
                    .any(|piece| piece.position == self.cursor)
                {
                    self.selected = Some(self.cursor);
                    self.notice =
                        "Piece selected. Enter an empty home square to move · d remove.".into();
                    return;
                }
                match draft.place_next(self.cursor) {
                    Err(DeploymentDraftError::Occupied) => {
                        self.notice =
                            "That square is already occupied. Move the cursor to an empty square."
                                .into()
                    }
                    Err(DeploymentDraftError::OutsideHome) => {
                        self.notice = "Choose a square in your home rows.".into()
                    }
                    Err(DeploymentDraftError::NoUnplacedPiece) => {
                        self.notice =
                            "All pieces are placed. Press f to finalize, or edit the draft.".into();
                    }
                    Err(_) => {}
                    Ok(piece) => {
                        let placed = draft.pieces().len();
                        self.notice = format!(
                            "Placed {} of 21: {piece:?}. Press f to finalize when ready.",
                            placed
                        );
                    }
                }
            }
            KeyCode::Char('f') => self.finalize_deployment(player),
            _ => {}
        }
    }

    fn apply_smart_deployment(&mut self, player: Player, reroll: bool) {
        let Some(budget) = CandidateBudget::new(self.candidate_budget) else {
            self.notice = "Choose a valid finite decision budget.".into();
            return;
        };
        let level = self
            .practice_settings
            .map_or(self.intelligence_level, |settings| settings.level);
        let draft = &mut self.deployment_drafts[player_index(player)];
        if reroll && !draft.can_automate() {
            self.notice = "No automated or unplaced pieces are available to reroll.".into();
            return;
        }
        match local_play::apply_smart_completion(draft, level, budget, self.smart_ordinal) {
            Ok(ordinal) => {
                self.smart_ordinal = self.smart_ordinal.wrapping_add(1);
                self.notice = format!(
                    "Smart completion {} ({}) applied: {}/21 placed. Press f to finalize.",
                    ordinal + 1,
                    local_play::smart_strategy(level, ordinal).name(),
                    self.deployment_drafts[player_index(player)].pieces().len()
                );
            }
            Err(SmartDeploymentError::Generate(error)) => {
                self.notice = format!("Could not generate Smart completion: {error}")
            }
            Err(SmartDeploymentError::Apply(error)) => {
                self.notice = format!("Could not apply Smart completion: {error}")
            }
        }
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

    fn finalize_deployment(&mut self, player: Player) {
        match self.deployment_drafts[player_index(player)]
            .clone()
            .finalize()
        {
            Ok(pieces) => {
                self.setup.deployments[player_index(player)] = pieces;
                self.deployment_completed(player);
            }
            Err(error) => {
                self.notice = format!("Cannot finalize deployment: {error}");
            }
        }
    }

    fn start_practice_match(&mut self, player: Player) {
        let Some(settings) = self.practice_settings else {
            return;
        };
        match local_play::start_practice(
            settings.human,
            &self.setup.deployments[player_index(player)],
            self.setup.first_player,
            settings.level,
            settings.budget,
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
            Err(LocalMatchError::Deployment { error, .. }) => {
                self.notice = format!("Could not generate intelligence deployment: {error}")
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
                self.deployment_drafts[player_index(player)] = DeploymentDraft::new(player);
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
            menu_area(areas[1]),
        ),
        Screen::Playing | Screen::Finished => draw_game(frame, app, areas[1]),
        Screen::Demo => draw_demo(frame, app, areas[1]),
    }
    let controls = if matches!(app.screen, Screen::Deploy(_)) {
        "Enter edit · p Smart · n reroll · r Random · f finalize · x discard · q quit"
    } else {
        "click board select/place/move · wheel moves cursor · arrows/Enter · q quit"
    };
    frame.render_widget(
        Paragraph::new(vec![Line::from(app.notice.as_str()), Line::from(controls)])
            .block(Block::default().borders(Borders::TOP))
            .wrap(Wrap { trim: true }),
        areas[2],
    );
}

fn menu_area(area: Rect) -> Rect {
    let width = area.width.min(72);
    let height = area.height.min(20);
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

fn draw_choice(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let text = format!("First move (every new match)\n\n   ◀  {:?}  ▶\n\nHot-seat: Enter\nPractice against intelligence: i\nWatch two agents: a\nCreate network room: n\nJoin room: set GOTG_ROOM_CODE, then j\nServer URL: GOTG_SERVER (default http://127.0.0.1:3000)\n\n{}", app.setup.first_player, app.notice);
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().title("Setup").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        menu_area(area),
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
        menu_area(area),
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
        menu_area(area),
    );
}

fn draw_deployment(frame: &mut Frame<'_>, app: &App, player: Player, area: ratatui::layout::Rect) {
    let split = board_and_sidebar_areas(area);
    let draft = &app.deployment_drafts[player_index(player)];
    let army = draft.pieces();
    let board_pieces = board_pieces(player, army);
    let board = board_lines(
        None,
        &app.cursor,
        app.selected,
        None,
        &board_pieces,
        BoardLayout::fit(split[0]),
    );
    frame.render_widget(
        Paragraph::new(board).block(
            Block::default()
                .title(format!("{player:?} deployment — private"))
                .borders(Borders::ALL),
        ),
        split[0],
    );
    let next = draft
        .next_piece()
        .map(|piece| format!("Next piece\n\n{piece:?}"))
        .unwrap_or_else(|| "All roster pieces placed".into());
    let room = app
        .room_code
        .as_deref()
        .map(|code| format!("\n\nRoom code: {code}"))
        .unwrap_or_default();
    let info = format!("{next}\n\nPlaced: {}/21\nAuto: {}\nEmpty: {}{room}\n\nEnter place/select/move\nd remove · x discard\nr Random · p Smart\nn reroll · f finalize", army.len(), draft.automated_count(), 21usize.saturating_sub(army.len()));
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
    let board = board_lines(
        None,
        &app.cursor,
        None,
        None,
        &pieces,
        BoardLayout::fit(split[0]),
    );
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
    let formations = app.demo_setup.map(|setup| {
        format!(
            "White formation {} (w/W)\n{}\nBlack formation {} (k/K)\n{}\nEnter start · x back",
            setup.ordinal(Player::White) + 1,
            setup.strategy(Player::White).name(),
            setup.ordinal(Player::Black) + 1,
            setup.strategy(Player::Black).name()
        )
    });
    let playback = if let Some(formations) = formations.as_deref() {
        formations
    } else if app.autoplay_running {
        "p pause · x stop"
    } else {
        "p play · s step · x stop"
    };
    let info = format!(
        "White: {}\nBlack: {}\nBudget: {}\n\n{turn}\n\nSteps: {} / 500\n\n{playback}\n\n{last_action}\n\n{}",
        level_name(app.white_level),
        level_name(app.black_level),
        app.candidate_budget,
        app.autoplay.as_ref().map_or(0, AutoplaySession::steps),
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
        menu_area(area),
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
        BoardLayout::fit(split[0]),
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
    layout: BoardLayout,
) -> Vec<Line<'static>> {
    let width = usize::from(layout.width);
    let margin = " ".repeat(usize::from(ROW_LABEL_WIDTH + layout.left));
    let files = || (b'A'..=b'I').map(|file| Span::raw(format!("{:^width$}", file as char)));
    let mut header = vec![Span::raw(margin.clone())];
    header.extend(files());
    let mut lines = vec![Line::from(header)];
    for row in (0..8).rev() {
        for line in 0..layout.height {
            let is_label_line = line == (layout.height - 1) / 2;
            let row_label = if is_label_line {
                format!("{row:^6}")
            } else {
                " ".repeat(usize::from(ROW_LABEL_WIDTH))
            };
            let mut spans = vec![Span::styled(
                format!("{}{row_label}", " ".repeat(usize::from(layout.left))),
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
                let modifier = if is_selected || is_legal_drop || is_hovered_drop {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                };
                // Tall squares draw each piece as a tile inside the square.
                let tiled = layout.height >= 3;
                let edge_line = tiled && (line == 0 || line == layout.height - 1);
                match board_piece {
                    Some(piece) if tiled && !edge_line => {
                        let (tile_fg, tile_bg) = if is_selected {
                            (Color::Black, Color::Yellow)
                        } else {
                            match piece.owner {
                                Player::White => (Color::Black, Color::Rgb(238, 232, 218)),
                                Player::Black => (Color::Cyan, Color::Rgb(8, 8, 8)),
                            }
                        };
                        let inner = width - 2;
                        let label = if is_label_line { text.as_str() } else { "" };
                        let square = Style::default().bg(bg);
                        spans.push(Span::styled(" ", square));
                        spans.push(Span::styled(
                            format!("{label:^inner$}"),
                            Style::default()
                                .fg(tile_fg)
                                .bg(tile_bg)
                                .add_modifier(Modifier::BOLD),
                        ));
                        spans.push(Span::styled(" ", square));
                    }
                    _ => {
                        let label = if is_label_line { text.as_str() } else { "" };
                        spans.push(Span::styled(
                            format!("{label:^width$}"),
                            Style::default().fg(color).bg(bg).add_modifier(modifier),
                        ));
                    }
                }
            }
            lines.push(Line::from(spans));
        }
    }
    let mut footer = vec![Span::raw(margin)];
    footer.extend(files());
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
    let sidebar = (area.width.saturating_mul(28) / 100).min(46);
    let areas = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(sidebar)])
        .split(area);
    [areas[0], areas[1]]
}

const ROW_LABEL_WIDTH: u16 = 6;

/// Terminal cells used by one board square, and the padding that centres the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BoardLayout {
    width: u16,
    height: u16,
    left: u16,
}

impl BoardLayout {
    const COMPACT: Self = Self {
        width: 5,
        height: 1,
        left: 0,
    };

    /// Largest squares that fit the bordered panel, never smaller than compact.
    fn fit(area: Rect) -> Self {
        let inner_width = area.width.saturating_sub(2 + ROW_LABEL_WIDTH);
        // Two borders plus the file letters above and below the board.
        let rows = (area.height.saturating_sub(4) / 8).clamp(1, 6);
        let columns = (inner_width / 9).max(Self::COMPACT.width);
        // A terminal cell is about twice as tall as wide, so keep squares wide.
        let height = rows.min(columns / 3).max(1);
        let width = columns.min(height * 4).max(Self::COMPACT.width);
        Self {
            width,
            height,
            left: inner_width.saturating_sub(width * 9) / 2,
        }
    }
}

fn board_position(area: Rect, column: u16, row: u16) -> Option<Position> {
    let layout = BoardLayout::fit(area);
    if area.width < ROW_LABEL_WIDTH + layout.width * 9 + 2 {
        return None;
    }
    let board_column = column.checked_sub(area.x + 1 + ROW_LABEL_WIDTH + layout.left)?;
    let board_row = row.checked_sub(area.y + 2)?;
    if board_column >= layout.width * 9 || board_row >= layout.height * 8 {
        return None;
    }
    Some(Position {
        row: (7 - board_row / layout.height) as u8,
        col: (board_column / layout.width) as u8,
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

#[cfg(test)]
mod tests {
    use super::*;
    use gotg_core::PieceId;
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
        assert_eq!(app.screen, Screen::Deploy(Player::Black));
        app.handle(KeyCode::Char('f'));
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
        // A random opponent reply can even end the game.
        assert!(matches!(app.screen, Screen::Playing | Screen::Finished));
        // The opponent is seeded randomly, so its reply may be a challenge.
        assert!(app.notice.starts_with("Intelligence "), "{}", app.notice);
        assert!(
            !app.notice.starts_with("Intelligence stopped"),
            "{}",
            app.notice
        );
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
    fn smart_and_random_completion_update_the_editable_draft_without_finalizing() {
        let mut app = App::new();
        app.handle(KeyCode::Char('i'));
        app.handle(KeyCode::Enter);
        app.handle(KeyCode::Enter);
        let manual = app.deployment_drafts[0].pieces()[0].clone();
        assert_eq!(app.deployment_drafts[0].pieces().len(), 1);

        app.handle(KeyCode::Char('p'));
        assert!(app.deployment_drafts[0].is_complete());
        assert!(app.deployment_drafts[0].pieces().contains(&manual));
        assert_eq!(app.screen, Screen::Deploy(Player::White));
        assert_eq!(app.setup.deployments[0].len(), 0);

        app.handle(KeyCode::Char('n'));
        assert_eq!(app.deployment_drafts[0].automated_count(), ROSTER.len() - 1);
        assert!(app.deployment_drafts[0].pieces().contains(&manual));
        app.handle(KeyCode::Char('r'));
        assert_eq!(app.deployment_drafts[0].automated_count(), ROSTER.len() - 1);
        assert!(app.deployment_drafts[0].pieces().contains(&manual));
        app.handle(KeyCode::Char('f'));
        assert_eq!(app.setup.deployments[0].len(), ROSTER.len());
        assert_eq!(app.screen, Screen::Playing);
    }

    #[test]
    fn deployment_remove_requires_confirmation_and_cancel_preserves_the_draft() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        app.handle(KeyCode::Enter);
        let position = app.deployment_drafts[0].pieces()[0].position;
        app.handle(KeyCode::Enter);
        assert_eq!(app.selected, Some(position));
        app.handle(KeyCode::Char('d'));
        assert!(app.deployment_confirmation.is_some());
        app.handle(KeyCode::Char('n'));
        assert_eq!(app.deployment_drafts[0].pieces().len(), 1);
        assert_eq!(app.selected, Some(position));

        app.handle(KeyCode::Char('d'));
        app.handle(KeyCode::Char('y'));
        assert!(app.deployment_drafts[0].pieces().is_empty());
        assert_eq!(app.selected, None);
    }

    #[test]
    fn moving_automated_placement_protects_it_from_random_rerolls() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        app.handle(KeyCode::Char('r'));
        let from = app.deployment_drafts[0]
            .pieces()
            .iter()
            .find(|piece| app.deployment_drafts[0].is_automated(piece.position))
            .expect("automated placement")
            .position;
        let to = (0..3)
            .flat_map(|row| (0..9).map(move |col| Position { row, col }))
            .find(|position| {
                app.deployment_drafts[0]
                    .pieces()
                    .iter()
                    .all(|piece| piece.position != *position)
            })
            .expect("an empty home square");
        app.cursor = from;
        app.handle(KeyCode::Enter);
        app.cursor = to;
        app.handle(KeyCode::Enter);
        let moved = app.deployment_drafts[0]
            .pieces()
            .iter()
            .find(|piece| piece.position == to)
            .cloned()
            .expect("moved piece");
        assert!(!app.deployment_drafts[0].is_automated(to));
        app.handle(KeyCode::Char('r'));
        assert!(app.deployment_drafts[0].pieces().contains(&moved));
        assert_eq!(app.deployment_drafts[0].automated_count(), ROSTER.len() - 1);
    }

    #[test]
    fn discarding_deployment_requires_confirmation() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        app.handle(KeyCode::Enter);
        app.handle(KeyCode::Char('x'));
        app.handle(KeyCode::Char('n'));
        assert_eq!(app.deployment_drafts[0].pieces().len(), 1);
        app.handle(KeyCode::Char('x'));
        app.handle(KeyCode::Char('y'));
        assert!(app.deployment_drafts[0].pieces().is_empty());
        assert_eq!(app.screen, Screen::Deploy(Player::White));
    }

    #[test]
    fn incomplete_draft_cannot_finalize_or_advance_the_mode() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        app.handle(KeyCode::Enter);
        app.handle(KeyCode::Char('f'));
        assert_eq!(app.screen, Screen::Deploy(Player::White));
        assert_eq!(app.setup.deployments[0].len(), 0);
        assert!(app.notice.starts_with("Cannot finalize deployment:"));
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
        assert_eq!(first.autoplay.as_ref().map(AutoplaySession::steps), Some(0));
        for app in [&mut first, &mut second] {
            // Enter starts the game playing; pause it to step by hand.
            app.handle(KeyCode::Enter);
            app.handle(KeyCode::Char('p'));
        }
        first.handle(KeyCode::Char('s'));
        second.handle(KeyCode::Char('s'));
        assert_eq!(first.autoplay.as_ref().map(AutoplaySession::steps), Some(1));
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

        first.autoplay = first.autoplay.take().map(|demo| demo.with_step_limit(1));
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

    /// Terminal coordinates of the middle of a board square.
    fn square_centre(board: Rect, position: Position) -> (u16, u16) {
        let layout = BoardLayout::fit(board);
        let column = board.x
            + 1
            + ROW_LABEL_WIDTH
            + layout.left
            + u16::from(position.col) * layout.width
            + layout.width / 2;
        let row = board.y + 2 + u16::from(7 - position.row) * layout.height + layout.height / 2;
        (column, row)
    }

    #[test]
    fn mouse_click_places_a_deployment_piece_and_wheel_moves_cursor() {
        let mut app = App::new();
        app.screen = Screen::Deploy(Player::White);
        let area = Rect::new(0, 0, 100, 40);
        let board = board_and_sidebar_areas(main_area(area))[0];
        let (column, row) = square_centre(board, Position { row: 0, col: 0 });

        app.handle_mouse(
            mouse(MouseEventKind::Down(MouseButton::Left), column, row),
            area,
        );

        assert_eq!(app.deployment_drafts[0].pieces().len(), 1);
        assert_eq!(
            app.deployment_drafts[0].pieces()[0].position,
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
            let (column, row) = square_centre(board, position);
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
            let (column, row) = square_centre(board, position);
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
            BoardLayout::COMPACT,
        );
        let hovered_lines = board_lines(
            Some(view),
            &legal,
            Some(from),
            Some(from),
            &pieces,
            BoardLayout::COMPACT,
        );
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
        let lines = board_lines(
            None,
            &Position { row: 0, col: 8 },
            None,
            None,
            &pieces,
            BoardLayout::COMPACT,
        );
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
            BoardLayout::COMPACT,
        );

        assert_eq!(lines[1].spans[1].content.trim(), "B:??");
    }

    #[test]
    fn deployment_places_twenty_one_unique_home_squares_before_handoff() {
        let mut app = App::new();
        app.handle(KeyCode::Enter);
        while app.deployment_drafts[0].pieces().len() < ROSTER.len() {
            if app.deployment_drafts[0]
                .pieces()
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
                if app.deployment_drafts[0].pieces().len() < ROSTER.len() {
                    if app.cursor.col < 8 {
                        app.handle(KeyCode::Right);
                    } else {
                        app.handle(KeyCode::Up);
                        app.cursor.col = 0;
                    }
                }
            }
        }
        assert_eq!(app.screen, Screen::Deploy(Player::White));
        app.handle(KeyCode::Char('f'));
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
        app.deployment_drafts = [
            DeploymentDraft::from_placements(Player::White, deployment(Player::White)).unwrap(),
            DeploymentDraft::from_placements(Player::Black, deployment(Player::Black)).unwrap(),
        ];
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

    #[test]
    fn board_scales_with_the_terminal_and_clicks_stay_aligned() {
        let compact = BoardLayout::fit(Rect::new(0, 0, 57, 18));
        assert_eq!((compact.width, compact.height), (5, 1));
        let area = Rect::new(0, 3, 191, 55);
        let layout = BoardLayout::fit(area);
        assert!(layout.width > 5 && layout.height >= 3);
        assert!(layout.width * 9 + ROW_LABEL_WIDTH + 2 <= area.width);
        assert!(layout.height * 8 + 4 <= area.height);
        let left = area.x + 1 + ROW_LABEL_WIDTH + layout.left;
        let last_column = left + layout.width * 9 - 1;
        let last_row = area.y + 2 + layout.height * 8 - 1;
        assert_eq!(
            board_position(area, left, area.y + 2),
            Some(Position { row: 7, col: 0 })
        );
        assert_eq!(
            board_position(area, last_column, last_row),
            Some(Position { row: 0, col: 8 })
        );
        assert_eq!(board_position(area, last_column + 1, last_row), None);
    }
}
