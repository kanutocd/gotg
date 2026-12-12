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
use gotg_core::ROSTER;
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
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    FirstTurn,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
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

    fn current_turn_piece(&self, position: Position) -> bool {
        let Some(view) = self.session.as_ref().and_then(ClientSession::view) else {
            return false;
        };
        let ViewGameState::InProgress { turn, .. } = view.state else {
            return false;
        };
        view.pieces
            .iter()
            .any(|piece| piece.owner == turn && piece.position == position)
    }

    fn handle_deploy(&mut self, player: Player, key: KeyCode) {
        match key {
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

    fn deployment_completed(&mut self, player: Player) {
        if let Some(network) = &self.network {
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
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let Some(view) = session.view() else { return };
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
    app.config = config.clone();
    app.setup.first_player = config.first_player;
    match config.startup_mode {
        ClientStartupMode::Interactive => {}
        ClientStartupMode::CreateRoom => app.start_network(None),
        ClientStartupMode::JoinRoom => app.start_network(config.room_code),
    }
    loop {
        app.poll_network();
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
    let text = format!("Choose first turn\n\n   ◀  {:?}  ▶\n\nHot-seat: Enter\nCreate network room: n\nJoin room: set GOTG_ROOM_CODE, then j\nServer URL: GOTG_SERVER (default http://127.0.0.1:3000)\n\n{}", app.setup.first_player, app.notice);
    frame.render_widget(
        Paragraph::new(text)
            .block(Block::default().title("Setup").borders(Borders::ALL))
            .wrap(Wrap { trim: true }),
        area,
    );
}

fn draw_deployment(frame: &mut Frame<'_>, app: &App, player: Player, area: ratatui::layout::Rect) {
    let split = board_and_sidebar_areas(area);
    let army = &app.setup.deployments[player_index(player)];
    let board = board_lines(None, &app.cursor, None, None, army);
    frame.render_widget(
        Paragraph::new(board).block(
            Block::default()
                .title(format!("{player:?} deployment — private"))
                .borders(Borders::ALL),
        ),
        split[0],
    );
    let next = ROSTER
        .get(army.len())
        .map(|piece| format!("Next piece\n\n{piece:?}"))
        .unwrap_or_else(|| "Deployment complete".into());
    let room = app
        .room_code
        .as_deref()
        .map(|code| format!("\n\nRoom code: {code}"))
        .unwrap_or_default();
    let info = format!("{next}\n\nPlaced: {}/21\n\nEmpty squares: {}{room}\n\nClick a home square or use arrows + Enter to place.", army.len(), 21usize.saturating_sub(army.len()));
    frame.render_widget(
        Paragraph::new(info)
            .block(Block::default().title("Deployment").borders(Borders::ALL))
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
    let Some(view) = app.session.as_ref().and_then(ClientSession::view) else {
        return;
    };
    let cells: Vec<_> = view
        .pieces
        .iter()
        .map(|item| DeploymentPiece {
            position: item.position,
            piece: match item.piece {
                MaskedPiece::Visible(rank) => rank,
                MaskedPiece::Hidden { .. } => Piece::Private,
            },
        })
        .collect();
    let board = board_lines(Some(view), &app.cursor, app.selected, app.drag_from, &cells);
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
    pieces: &[DeploymentPiece],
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
            let text = pieces
                .iter()
                .find(|piece| piece.position == position)
                .map(|piece| piece_abbreviation(view, position, piece.piece))
                .unwrap_or_else(|| "  ·  ".into());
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
                Color::White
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

fn piece_abbreviation(view: Option<&PlayerView>, position: Position, piece: Piece) -> String {
    let Some(view) = view else {
        return piece_abbreviation_text(piece);
    };
    match view
        .pieces
        .iter()
        .find(|item| item.position == position)
        .map(|item| &item.piece)
    {
        Some(MaskedPiece::Visible(rank)) => piece_abbreviation_text(*rank),
        Some(MaskedPiece::Hidden { .. }) => " ?? ".into(),
        None => piece_abbreviation_text(piece),
    }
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

#[cfg(test)]
mod tests {
    use super::*;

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
            piece_abbreviation(Some(view), enemy_piece.position, Piece::Private),
            " ?? "
        );
    }
}
