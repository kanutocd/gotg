//! UI-neutral setup, validation guidance, and match-session APIs for GotG clients.
//!
//! Hot-seat behavior is shared across frontends. In network games, legality
//! helpers are presentation guidance; the server remains authoritative.
//!
//! # Hot-seat setup example
//!
//! ```
//! use gotg_client::{place_deployment_piece, HotSeatSetup};
//! use gotg_core::{Player, Position};
//! let mut setup = HotSeatSetup::default();
//! let piece = place_deployment_piece(
//!     &mut setup.deployments, Player::White, Position { row: 0, col: 0 }
//! )?;
//! assert_eq!(setup.deployments[0][0].piece, piece);
//! # Ok::<(), gotg_client::DeploymentError>(())
//! ```

pub mod local_play;

use gotg_core::{
    validate_deployment, BoardState, ChallengeResult, GameAction, GameError, GameState, Piece,
    PieceId, PlacedPiece, Player, PlayerView, Position, PublicGameHistory, ViewGameState,
    PUBLIC_GAME_HISTORY_VERSION, ROSTER,
};
use gotg_protocol::{
    ClientCommand, ClientMessage, DeploymentPiece, ServerEvent, ServerMessage, PROTOCOL_VERSION,
};
use rand::thread_rng;
use rand::{seq::SliceRandom, Rng};
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::net::TcpStream;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
use thiserror::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeploymentError {
    /// The square is outside the player's three home rows.
    OutsideHome,
    /// Another piece already occupies the square.
    Occupied,
    /// All roster pieces have already been placed.
    Complete,
}

/// Current version of the portable saved-formation JSON format.
pub const SAVED_FORMATION_FORMAT_VERSION: u16 = 1;

/// A named, versioned deployment belonging to one player.
///
/// The piece list contains exactly one player's 21 pieces and their home-zone
/// coordinates. It contains no opponent data or match identifiers. Call
/// [`Self::validate_for`] after decoding untrusted JSON and before using it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedFormation {
    format_version: u16,
    name: String,
    pieces: Vec<DeploymentPiece>,
}

/// Validation failures for a saved formation.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum SavedFormationError {
    /// The saved file uses an unsupported format version.
    #[error("unsupported saved formation format version {0}")]
    UnsupportedVersion(u16),
    /// Names must be non-empty after trimming and at most 48 characters long.
    #[error("formation name must contain 1 to 48 characters after trimming")]
    InvalidName,
    /// The pieces do not form a valid deployment for the selected player.
    #[error(transparent)]
    InvalidDeployment(#[from] GameError),
}

impl SavedFormation {
    /// Creates a saved formation after validating its name and full deployment.
    pub fn new(
        name: impl Into<String>,
        pieces: Vec<DeploymentPiece>,
        player: Player,
    ) -> Result<Self, SavedFormationError> {
        let formation = Self {
            format_version: SAVED_FORMATION_FORMAT_VERSION,
            name: name.into(),
            pieces,
        };
        formation.validate_for(player)?;
        Ok(formation)
    }

    /// Returns the format version stored in this formation.
    pub fn format_version(&self) -> u16 {
        self.format_version
    }

    /// Returns the player-facing formation name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns this player's deployment pieces and positions.
    pub fn pieces(&self) -> &[DeploymentPiece] {
        &self.pieces
    }

    /// Validates the format, name, exact roster, coordinates, and home zone.
    pub fn validate_for(&self, player: Player) -> Result<(), SavedFormationError> {
        if self.format_version != SAVED_FORMATION_FORMAT_VERSION {
            return Err(SavedFormationError::UnsupportedVersion(self.format_version));
        }
        let name_length = self.name.trim().chars().count();
        if name_length == 0 || name_length > 48 {
            return Err(SavedFormationError::InvalidName);
        }
        let deployment: Vec<_> = self
            .pieces
            .iter()
            .map(|placed| (placed.piece, placed.position))
            .collect();
        validate_deployment(player, &deployment)?;
        Ok(())
    }
}

/// Returns whether a visible piece can be dropped on a destination in the current player view.
/// This is UI guidance only; the authoritative game or server still validates submitted moves.
pub fn is_legal_move_destination(view: &PlayerView, from: Position, to: Position) -> bool {
    view.legal_move_destinations(from)
        .iter()
        .any(|destination| destination.position == to)
}

/// Returns the ID for a piece in a locally hosted match, based on its starting square.
///
/// Opponents can see piece IDs, so an ID must not depend on a piece's rank or on
/// the order in which a deployment was built. Starting squares are already public
/// and unique, which also keeps seeded local matches reproducible.
pub fn local_piece_id(position: Position) -> PieceId {
    PieceId(u32::from(position.row) * 9 + u32::from(position.col))
}

/// Shared hot-seat setup data used by the terminal, desktop, and browser frontends.
pub struct HotSeatSetup {
    /// Player who takes the first turn after setup.
    pub first_player: Player,
    /// White and Black deployments, indexed in that order.
    pub deployments: [Vec<DeploymentPiece>; 2],
}

/// A player's editable deployment before it is submitted to a match.
///
/// The draft may be partial while the player places or removes pieces. It is
/// validated as a complete deployment only when [`Self::finalize`] is called.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeploymentDraft {
    player: Player,
    pieces: Vec<DeploymentPiece>,
    automated_positions: std::collections::BTreeSet<Position>,
}

/// An invalid edit to a deployment draft.
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum DeploymentDraftError {
    /// A placement or destination is outside this player's home rows.
    #[error("deployment square is outside the player's home rows")]
    OutsideHome,
    /// Another draft piece already occupies the requested square.
    #[error("deployment square is occupied")]
    Occupied,
    /// The requested piece is not currently placed in the draft.
    #[error("no piece is placed on that square")]
    PieceNotFound,
    /// Every roster piece is already placed.
    #[error("all roster pieces are already placed")]
    NoUnplacedPiece,
    /// The piece roster or coordinates in a partial draft are malformed.
    #[error("partial deployment contains duplicate, unknown, or out-of-zone placements")]
    InvalidPartialDeployment,
    /// The final draft is not a valid complete deployment.
    #[error(transparent)]
    InvalidCompleteDeployment(#[from] GameError),
    /// A generated completion moved or removed a piece already in the draft.
    #[error("completion must preserve every existing draft placement")]
    CompletionChangedExistingPlacement,
}

impl DeploymentDraft {
    /// Creates an empty deployment draft for `player`.
    pub fn new(player: Player) -> Self {
        Self {
            player,
            pieces: Vec::with_capacity(ROSTER.len()),
            automated_positions: std::collections::BTreeSet::new(),
        }
    }

    /// Creates a draft from existing placements after validating the partial roster.
    pub fn from_placements(
        player: Player,
        pieces: Vec<DeploymentPiece>,
    ) -> Result<Self, DeploymentDraftError> {
        let draft = Self {
            player,
            pieces,
            automated_positions: std::collections::BTreeSet::new(),
        };
        draft.validate_partial()?;
        Ok(draft)
    }

    /// Returns the player whose home zone this draft belongs to.
    pub fn player(&self) -> Player {
        self.player
    }

    /// Returns the pieces currently placed in the draft.
    pub fn pieces(&self) -> &[DeploymentPiece] {
        &self.pieces
    }

    /// Returns the number of pieces currently placed by automation.
    pub fn automated_count(&self) -> usize {
        self.automated_positions.len()
    }

    /// Returns whether the piece at `position` was placed by automation and
    /// has not since been moved by the player.
    pub fn is_automated(&self, position: Position) -> bool {
        self.automated_positions.contains(&position)
    }

    /// Returns whether another automated completion can place or reroll pieces.
    pub fn can_automate(&self) -> bool {
        self.next_piece().is_some() || !self.automated_positions.is_empty()
    }

    /// Returns the first roster piece that has not yet been placed.
    pub fn next_piece(&self) -> Option<Piece> {
        ROSTER.iter().enumerate().find_map(|(index, piece)| {
            let required_count = ROSTER[..=index]
                .iter()
                .filter(|roster_piece| *roster_piece == piece)
                .count();
            let placed_count = self
                .pieces
                .iter()
                .filter(|placed| placed.piece == *piece)
                .count();
            (placed_count < required_count).then_some(*piece)
        })
    }

    /// Returns whether this draft is a complete, valid deployment.
    pub fn is_complete(&self) -> bool {
        self.validate_complete().is_ok()
    }

    /// Places the next unplaced roster piece into an empty home square.
    pub fn place_next(&mut self, position: Position) -> Result<Piece, DeploymentDraftError> {
        if !self.in_home(position) {
            return Err(DeploymentDraftError::OutsideHome);
        }
        if self.pieces.iter().any(|placed| placed.position == position) {
            return Err(DeploymentDraftError::Occupied);
        }
        let piece = self
            .next_piece()
            .ok_or(DeploymentDraftError::NoUnplacedPiece)?;
        self.pieces.push(DeploymentPiece { piece, position });
        Ok(piece)
    }

    /// Moves a placed piece to an empty square in this player's home zone.
    pub fn move_piece(&mut self, from: Position, to: Position) -> Result<(), DeploymentDraftError> {
        if !self.in_home(to) {
            return Err(DeploymentDraftError::OutsideHome);
        }
        if self.pieces.iter().any(|placed| placed.position == to) {
            return Err(DeploymentDraftError::Occupied);
        }
        let Some(piece) = self
            .pieces
            .iter_mut()
            .find(|placed| placed.position == from)
        else {
            return Err(DeploymentDraftError::PieceNotFound);
        };
        piece.position = to;
        self.automated_positions.remove(&from);
        Ok(())
    }

    /// Returns a placed piece to the unplaced roster.
    pub fn remove_piece(
        &mut self,
        position: Position,
    ) -> Result<DeploymentPiece, DeploymentDraftError> {
        let Some(index) = self
            .pieces
            .iter()
            .position(|placed| placed.position == position)
        else {
            return Err(DeploymentDraftError::PieceNotFound);
        };
        let removed = self.pieces.remove(index);
        self.automated_positions.remove(&position);
        Ok(removed)
    }

    /// Randomly fills unplaced pieces and rerolls automation-generated placements.
    /// Manually placed and manually adjusted pieces remain fixed.
    pub fn fill_randomly(&mut self) {
        let player_index = usize::from(self.player == Player::Black);
        let mut deployments = [Vec::new(), Vec::new()];
        let protected: Vec<_> = self
            .pieces
            .iter()
            .filter(|placed| !self.automated_positions.contains(&placed.position))
            .cloned()
            .collect();
        deployments[player_index] = protected.clone();
        randomize_deployment(&mut deployments, self.player);
        self.pieces = std::mem::take(&mut deployments[player_index]);
        self.automated_positions = self
            .pieces
            .iter()
            .filter(|placed| !protected.contains(placed))
            .map(|placed| placed.position)
            .collect();
    }

    /// Applies a complete candidate if it preserves every manual placement.
    /// Existing automation-generated placements are replaced by the candidate.
    pub fn apply_completion(
        &mut self,
        candidate: Vec<DeploymentPiece>,
    ) -> Result<(), DeploymentDraftError> {
        let completed = Self::from_placements(self.player, candidate)?;
        completed.validate_complete()?;
        let protected: Vec<_> = self
            .pieces
            .iter()
            .filter(|placed| !self.automated_positions.contains(&placed.position))
            .cloned()
            .collect();
        if protected
            .iter()
            .any(|placed| !completed.pieces.contains(placed))
        {
            return Err(DeploymentDraftError::CompletionChangedExistingPlacement);
        }
        self.pieces = completed.pieces;
        self.automated_positions = self
            .pieces
            .iter()
            .filter(|placed| !protected.contains(placed))
            .map(|placed| placed.position)
            .collect();
        Ok(())
    }

    /// Validates and consumes the draft as a complete deployment.
    pub fn finalize(self) -> Result<Vec<DeploymentPiece>, DeploymentDraftError> {
        self.validate_complete()?;
        Ok(self.pieces)
    }

    fn in_home(&self, position: Position) -> bool {
        match self.player {
            Player::White => position.row <= 2,
            Player::Black => position.row >= 5,
        }
    }

    fn validate_partial(&self) -> Result<(), DeploymentDraftError> {
        let mut roster = ROSTER.to_vec();
        for placed in &self.pieces {
            if !self.in_home(placed.position) {
                return Err(DeploymentDraftError::OutsideHome);
            }
            let Some(index) = roster.iter().position(|piece| *piece == placed.piece) else {
                return Err(DeploymentDraftError::InvalidPartialDeployment);
            };
            if self
                .pieces
                .iter()
                .filter(|other| other.position == placed.position)
                .count()
                != 1
            {
                return Err(DeploymentDraftError::Occupied);
            }
            roster.remove(index);
        }
        Ok(())
    }

    fn validate_complete(&self) -> Result<(), DeploymentDraftError> {
        let deployment: Vec<_> = self
            .pieces
            .iter()
            .map(|placed| (placed.piece, placed.position))
            .collect();
        validate_deployment(self.player, &deployment)?;
        Ok(())
    }
}

impl Default for HotSeatSetup {
    fn default() -> Self {
        Self {
            first_player: Player::White,
            deployments: [
                Vec::with_capacity(ROSTER.len()),
                Vec::with_capacity(ROSTER.len()),
            ],
        }
    }
}

/// Adds the next roster piece to a player's deployment after checking the home zone and square.
///
/// The next rank follows [`gotg_core::ROSTER`]. Returns an error for an
/// occupied/out-of-zone square or after all 21 pieces are placed.
pub fn place_deployment_piece(
    deployments: &mut [Vec<DeploymentPiece>; 2],
    player: Player,
    position: Position,
) -> Result<Piece, DeploymentError> {
    let in_home = match player {
        Player::White => position.row <= 2,
        Player::Black => position.row >= 5,
    };
    if !in_home {
        return Err(DeploymentError::OutsideHome);
    }
    let army = &mut deployments[usize::from(player == Player::Black)];
    if army.iter().any(|placed| placed.position == position) {
        return Err(DeploymentError::Occupied);
    }
    let piece = ROSTER
        .get(army.len())
        .copied()
        .ok_or(DeploymentError::Complete)?;
    army.push(DeploymentPiece { piece, position });
    Ok(piece)
}

/// Randomly completes a player's deployment while preserving any pieces already placed.
///
/// Uses the platform RNG and fills remaining roster entries into open home
/// squares. Existing placements are preserved. Use
/// [`randomize_deployment_with_rng`] when reproducible output is needed.
pub fn randomize_deployment(deployments: &mut [Vec<DeploymentPiece>; 2], player: Player) {
    let mut rng = thread_rng();
    randomize_deployment_with_rng(deployments, player, &mut rng);
}

/// Randomly completes a deployment using the caller-provided random generator.
///
/// For the same valid partial deployment and same initial RNG state, this
/// produces the same completed army. Existing pieces and positions are kept;
/// missing roster entries are shuffled into unoccupied home-zone squares.
///
/// # Example
///
/// ```ignore
/// use gotg_client::randomize_deployment_with_rng;
/// use rand::{rngs::StdRng, SeedableRng};
///
/// let mut deployments = [Vec::new(), Vec::new()];
/// let mut rng = StdRng::seed_from_u64(42);
/// randomize_deployment_with_rng(&mut deployments, gotg_core::Player::White, &mut rng);
/// ```
pub fn randomize_deployment_with_rng<R: Rng + ?Sized>(
    deployments: &mut [Vec<DeploymentPiece>; 2],
    player: Player,
    rng: &mut R,
) {
    let army = &mut deployments[usize::from(player == Player::Black)];
    let mut remaining_pieces = ROSTER.to_vec();
    for placed in army.iter() {
        if let Some(index) = remaining_pieces
            .iter()
            .position(|piece| *piece == placed.piece)
        {
            remaining_pieces.remove(index);
        }
    }
    let start_row = if player == Player::White { 0 } else { 5 };
    let mut open_squares: Vec<_> = (start_row..start_row + 3)
        .flat_map(|row| (0..9).map(move |col| Position { row, col }))
        .filter(|position| army.iter().all(|placed| placed.position != *position))
        .collect();
    remaining_pieces.shuffle(rng);
    open_squares.shuffle(rng);
    army.extend(
        remaining_pieces
            .into_iter()
            .zip(open_squares)
            .map(|(piece, position)| DeploymentPiece { piece, position }),
    );
}

/// Native REST and WebSocket connection to a gotg-server room.
#[cfg(not(target_arch = "wasm32"))]
pub struct NetworkConnection {
    /// Room and player credentials returned by the server.
    pub credentials: gotg_protocol::RoomCredentials,
    /// Send commands to the connection worker through this channel.
    pub commands: Sender<ClientMessage>,
    /// Receive server events from this channel.
    pub events: Receiver<ServerMessage>,
    /// Receive transport state changes from the connection worker.
    pub statuses: Receiver<NetworkStatus>,
    connected: Arc<AtomicBool>,
}

/// Current state of a native room WebSocket connection.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NetworkStatus {
    /// The initial WebSocket handshake or first server view is pending.
    Connecting,
    /// The connection is open and has received its current server view.
    Connected,
    /// The socket dropped; the worker is retrying with the same room token.
    Reconnecting,
    /// The worker stopped and will not retry.
    Disconnected,
    /// The server rejected the room or token, so the worker stopped.
    Rejected,
    /// A newer connection took this seat, so the worker stopped.
    SeatTaken,
}

#[cfg(not(target_arch = "wasm32"))]
impl NetworkConnection {
    /// Creates a room when `room_code` is absent, otherwise joins the named room.
    /// Native clients share this transport; browser clients use browser WebSocket/fetch APIs.
    /// `server` must be an `http://` base URL. Setup failures are returned as
    /// strings; subsequent transport events arrive on the public event channel.
    pub fn open(
        server: &str,
        room_code: Option<&str>,
        first_player: Player,
    ) -> Result<Self, String> {
        let (path, body) = if let Some(code) = room_code {
            (format!("/rooms/{code}/join"), None)
        } else {
            let request = gotg_protocol::CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player,
            };
            (
                "/rooms".to_owned(),
                Some(serde_json::to_string(&request).map_err(|error| error.to_string())?),
            )
        };
        let response = http_request(server, &path, body.as_deref())?;
        let credentials: gotg_protocol::RoomCredentials = serde_json::from_str(&response)
            .map_err(|error| format!("Invalid room response: {error}"))?;
        let ws_url = format!(
            "{}/rooms/{}/ws?token={}",
            server.trim_end_matches('/').replacen("http://", "ws://", 1),
            credentials.room_code,
            credentials.reconnect_token
        );
        let (command_tx, command_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (status_tx, status_rx) = mpsc::channel();
        let connected = Arc::new(AtomicBool::new(false));
        let worker_connected = Arc::clone(&connected);
        std::thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = event_tx.send(ServerMessage::new(ServerEvent::Error {
                        message: error.to_string(),
                    }));
                    let _ = status_tx.send(NetworkStatus::Disconnected);
                    return;
                }
            };
            runtime.block_on(async move {
                use futures_util::{SinkExt, StreamExt};
                use tokio_tungstenite::tungstenite::Message;
                let _ = status_tx.send(NetworkStatus::Connecting);
                let mut retry_delay = Duration::from_millis(500);
                let mut has_connected = false;
                loop {
                    if has_connected {
                        // Never replay actions whose delivery was uncertain across a disconnect.
                        loop {
                            match command_rx.try_recv() {
                                Ok(_) => {}
                                Err(TryRecvError::Empty) => break,
                                Err(TryRecvError::Disconnected) => {
                                    let _ = status_tx.send(NetworkStatus::Disconnected);
                                    return;
                                }
                            }
                        }
                    }
                    let connection = tokio_tungstenite::connect_async(&ws_url).await;
                    let Ok((mut socket, _)) = connection else {
                        worker_connected.store(false, Ordering::Release);
                        let status = if has_connected {
                            NetworkStatus::Reconnecting
                        } else {
                            NetworkStatus::Connecting
                        };
                        let _ = status_tx.send(status);
                        tokio::time::sleep(retry_delay).await;
                        retry_delay = (retry_delay * 2).min(Duration::from_secs(10));
                        continue;
                    };

                    let mut first_server_event = false;
                    let mut ticker = tokio::time::interval(Duration::from_millis(50));
                    'socket: loop {
                        tokio::select! {
                            incoming = socket.next() => match incoming {
                                Some(Ok(Message::Text(text))) => {
                                    if let Ok(message) = serde_json::from_str::<ServerMessage>(&text) {
                                        if event_tx.send(message).is_err() {
                                            return;
                                        }
                                        if !first_server_event {
                                            first_server_event = true;
                                            worker_connected.store(true, Ordering::Release);
                                            retry_delay = Duration::from_millis(500);
                                            let _ = status_tx.send(NetworkStatus::Connected);
                                        }
                                    }
                                }
                                Some(Ok(Message::Close(frame))) => {
                                    let stopped = match frame.map(|frame| u16::from(frame.code)) {
                                        Some(gotg_protocol::CLOSE_INVALID_CREDENTIALS) => {
                                            NetworkStatus::Rejected
                                        }
                                        Some(gotg_protocol::CLOSE_SEAT_TAKEN) => {
                                            NetworkStatus::SeatTaken
                                        }
                                        _ => break 'socket,
                                    };
                                    worker_connected.store(false, Ordering::Release);
                                    let _ = status_tx.send(stopped);
                                    return;
                                }
                                None | Some(Err(_)) => break 'socket,
                                Some(Ok(Message::Ping(bytes))) => {
                                    if socket.send(Message::Pong(bytes)).await.is_err() {
                                        break 'socket;
                                    }
                                }
                                _ => {}
                            },
                            _ = ticker.tick() => {
                                if !first_server_event {
                                    continue;
                                }
                                loop {
                                    match command_rx.try_recv() {
                                        Ok(command) => {
                                            let Ok(text) = serde_json::to_string(&command) else {
                                                continue;
                                            };
                                            if socket.send(Message::Text(text)).await.is_err() {
                                                break 'socket;
                                            }
                                        }
                                        Err(TryRecvError::Empty) => break,
                                        Err(TryRecvError::Disconnected) => return,
                                    }
                                }
                            }
                        }
                    }
                    worker_connected.store(false, Ordering::Release);
                    let _ = status_tx.send(NetworkStatus::Reconnecting);
                    has_connected = true;
                    tokio::time::sleep(retry_delay).await;
                    retry_delay = (retry_delay * 2).min(Duration::from_secs(10));
                }
            });
        });
        Ok(Self {
            credentials,
            commands: command_tx,
            events: event_rx,
            statuses: status_rx,
            connected,
        })
    }

    /// Returns whether the socket has delivered its current authoritative view.
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    /// Sends a command only while connected to the room's current view.
    pub fn send(&self, command: ClientMessage) -> Result<(), String> {
        if !self.is_connected() {
            return Err("Waiting for the server connection and current view.".into());
        }
        self.commands
            .send(command)
            .map_err(|_| "Network connection worker has stopped.".into())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn http_request(server: &str, path: &str, body: Option<&str>) -> Result<String, String> {
    let authority = server
        .strip_prefix("http://")
        .ok_or_else(|| "Use an http:// server URL".to_owned())?;
    let mut stream =
        TcpStream::connect(authority).map_err(|error| format!("Cannot reach server: {error}"))?;
    let body = body.unwrap_or("");
    let method = if path.ends_with("/join") || !body.is_empty() {
        "POST"
    } else {
        "GET"
    };
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).map_err(|error| error.to_string())?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|error| error.to_string())?;
    let (headers, payload) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| "Malformed server response".to_owned())?;
    if !headers
        .lines()
        .next()
        .is_some_and(|line| line.contains(" 2"))
    {
        return Err(format!(
            "Server request failed: {}",
            headers.lines().next().unwrap_or("unknown status")
        ));
    }
    Ok(payload.to_owned())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientMode {
    /// Two players share a device; only the active player's ranks are shown.
    HotSeat,
    /// One player connects to the authoritative server.
    Network,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ClientStartupMode {
    /// Use the frontend's normal startup screen.
    #[default]
    Interactive,
    /// Start by creating a network room.
    CreateRoom,
    /// Start by joining the configured room.
    JoinRoom,
}

/// Common client startup settings; browsers apply URL query overrides in their JS shell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientConfig {
    /// Base URL for the server.
    pub server_url: String,
    /// Room code to join; absent means create a room.
    pub room_code: Option<String>,
    /// First mover when creating a room.
    pub first_player: Player,
    /// Startup flow preferred by the frontend.
    pub startup_mode: ClientStartupMode,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            server_url: "http://127.0.0.1:3000".into(),
            room_code: None,
            first_player: Player::White,
            startup_mode: ClientStartupMode::Interactive,
        }
    }
}

impl ClientConfig {
    /// Loads `GOTG_*` environment settings and applies CLI argument overrides.
    /// Invalid or incomplete values return a descriptive string error. This
    /// method is unavailable on wasm targets.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_env_and_args() -> Result<Self, String> {
        let mut config = Self {
            server_url: std::env::var("GOTG_SERVER").unwrap_or_else(|_| Self::default().server_url),
            room_code: std::env::var("GOTG_ROOM_CODE").ok(),
            first_player: match std::env::var("GOTG_FIRST_PLAYER").as_deref() {
                Ok("black") | Ok("Black") => Player::Black,
                Ok("white") | Ok("White") | Err(_) => Player::White,
                Ok(value) => return Err(format!("Invalid GOTG_FIRST_PLAYER: {value}")),
            },
            startup_mode: parse_startup_mode(&std::env::var("GOTG_MODE").unwrap_or_default())?,
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--server" => {
                    config.server_url = args
                        .next()
                        .ok_or_else(|| format!("Missing value after {arg}"))?;
                }
                "--room" => {
                    config.room_code = Some(
                        args.next()
                            .ok_or_else(|| format!("Missing value after {arg}"))?,
                    );
                }
                "--mode" => {
                    config.startup_mode = parse_startup_mode(
                        &args
                            .next()
                            .ok_or_else(|| format!("Missing value after {arg}"))?,
                    )?;
                }
                "--first-player" => {
                    config.first_player = match args
                        .next()
                        .ok_or_else(|| format!("Missing value after {arg}"))?
                        .to_lowercase()
                        .as_str()
                    {
                        "white" => Player::White,
                        "black" => Player::Black,
                        other => return Err(format!("Invalid first player: {other}")),
                    };
                }
                "--help" | "-h" => {
                    println!("gotg-tui [--mode interactive|create|join] [--server URL] [--room CODE] [--first-player white|black]\nEnvironment: GOTG_MODE, GOTG_SERVER, GOTG_ROOM_CODE, GOTG_FIRST_PLAYER");
                    std::process::exit(0);
                }
                other => return Err(format!("Unknown argument: {other}")),
            }
        }
        if config.startup_mode == ClientStartupMode::JoinRoom && config.room_code.is_none() {
            return Err("Join mode requires --room CODE or GOTG_ROOM_CODE".into());
        }
        Ok(config)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_env() -> Self {
        Self {
            server_url: std::env::var("GOTG_SERVER").unwrap_or_else(|_| Self::default().server_url),
            room_code: std::env::var("GOTG_ROOM_CODE").ok(),
            first_player: match std::env::var("GOTG_FIRST_PLAYER")
                .unwrap_or_default()
                .to_lowercase()
                .as_str()
            {
                "black" => Player::Black,
                _ => Player::White,
            },
            startup_mode: match std::env::var("GOTG_MODE")
                .unwrap_or_default()
                .to_lowercase()
                .as_str()
            {
                "create" => ClientStartupMode::CreateRoom,
                "join" => ClientStartupMode::JoinRoom,
                _ => ClientStartupMode::Interactive,
            },
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_startup_mode(value: &str) -> Result<ClientStartupMode, String> {
    match value.to_lowercase().as_str() {
        "" | "interactive" => Ok(ClientStartupMode::Interactive),
        "create" => Ok(ClientStartupMode::CreateRoom),
        "join" => Ok(ClientStartupMode::JoinRoom),
        _ => Err(format!("Invalid GOTG_MODE/--mode value: {value}")),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientStatus {
    /// Network session is awaiting its first server event.
    Connecting,
    /// Server requested this player's deployment.
    DeploymentRequired,
    /// Deployment was accepted.
    SetupAccepted,
    /// Waiting for the opponent.
    WaitingForOpponent,
    /// Match is active.
    InProgress,
    /// Match ended.
    Finished,
    /// Session encountered an error.
    Failed,
}

/// Result of dispatching a client action.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DispatchOutcome {
    /// Versioned command to send in network mode; absent for hot-seat play.
    pub outgoing: Option<ClientMessage>,
    /// Challenge result produced immediately in hot-seat mode.
    pub challenge: Option<ChallengeResult>,
}

#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum ClientError {
    /// The action is unsupported by the current session mode.
    #[error("action is not available in this client mode")]
    WrongMode,
    /// The action is not available to the active player.
    #[error("the active player cannot perform this action")]
    NotActive,
    /// The game has already ended.
    #[error("the game has finished")]
    Finished,
    /// The action does not match the current setup or connection lifecycle.
    #[error("action is invalid in the current setup or connection state")]
    InvalidState,
    /// A received player view was addressed to someone else.
    #[error("server sent a player view for the wrong player")]
    WrongViewer,
    /// The server message uses an unsupported protocol version.
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u16),
    /// The completed history uses an unsupported projection version.
    #[error("unsupported public game history version {0}")]
    UnsupportedHistoryVersion(u16),
    /// The server marked a history complete without a terminal final view.
    #[error("completed game history has no terminal final view")]
    InvalidCompletedHistory,
    /// The core rules rejected the requested action.
    #[error("game rule rejected the action: {0}")]
    Game(#[from] GameError),
}

enum SessionKind {
    HotSeat { board: BoardState },
    Network { player: Player },
}

/// Shared interaction state for local hot-seat and network clients.
///
/// The complete board stays private; callers can read only redacted
/// [`PlayerView`]s. Network actions are packaged for the authoritative server.
pub struct ClientSession {
    kind: SessionKind,
    view: Option<PlayerView>,
    status: ClientStatus,
    last_challenge: Option<(ChallengeResult, Vec<PieceId>)>,
    completed_history: Option<PublicGameHistory>,
    last_error: Option<String>,
}

impl ClientSession {
    /// Creates a hot-seat session from two complete deployments.
    ///
    /// Both rosters and home zones are validated by `gotg-core`. The initial
    /// view is for the first player. Invalid setups return [`ClientError::Game`].
    pub fn hot_seat(
        white: Vec<DeploymentPiece>,
        black: Vec<DeploymentPiece>,
        first_player: Player,
    ) -> Result<Self, ClientError> {
        let mut placements = Vec::with_capacity(42);
        for (owner, army) in [(Player::White, white), (Player::Black, black)] {
            for piece in army {
                placements.push(PlacedPiece {
                    id: local_piece_id(piece.position),
                    owner,
                    piece: piece.piece,
                    position: piece.position,
                });
            }
        }
        let board = BoardState::setup(placements, first_player)?;
        let viewer = local_actor(board.state()).ok_or(ClientError::Finished)?;
        Ok(Self {
            view: Some(board.to_player_view(viewer)),
            kind: SessionKind::HotSeat { board },
            status: ClientStatus::InProgress,
            last_challenge: None,
            completed_history: None,
            last_error: None,
        })
    }

    /// Creates a network session for `player`, initially awaiting server events.
    pub fn network(player: Player) -> Self {
        Self {
            kind: SessionKind::Network { player },
            view: None,
            status: ClientStatus::Connecting,
            last_challenge: None,
            completed_history: None,
            last_error: None,
        }
    }

    /// Returns whether this session is hot-seat or networked.
    pub fn mode(&self) -> ClientMode {
        match &self.kind {
            SessionKind::HotSeat { .. } => ClientMode::HotSeat,
            SessionKind::Network { .. } => ClientMode::Network,
        }
    }

    /// Returns the current session lifecycle status.
    pub fn status(&self) -> ClientStatus {
        self.status
    }

    /// Returns the latest redacted view, if one is available.
    pub fn view(&self) -> Option<&PlayerView> {
        self.view.as_ref()
    }

    /// Returns the player whose view is currently displayed.
    pub fn displayed_player(&self) -> Option<Player> {
        self.view.as_ref().map(|view| view.viewer)
    }

    /// Returns the latest challenge result and IDs of removed pieces.
    pub fn last_challenge(&self) -> Option<&(ChallengeResult, Vec<PieceId>)> {
        self.last_challenge.as_ref()
    }

    /// Returns the redacted completed-match history addressed to this player.
    pub fn completed_history(&self) -> Option<&PublicGameHistory> {
        self.completed_history.as_ref()
    }

    /// Returns the most recently received server error, if any.
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// Applies an action to the local core or creates a versioned message for the network.
    /// It never exposes or returns the authoritative board.
    pub fn dispatch(&mut self, command: ClientCommand) -> Result<DispatchOutcome, ClientError> {
        if let SessionKind::Network { player } = &self.kind {
            self.validate_network_command(*player, &command)?;
            self.last_error = None;
            return Ok(DispatchOutcome {
                outgoing: Some(ClientMessage {
                    version: PROTOCOL_VERSION,
                    command,
                }),
                challenge: None,
            });
        }
        match &mut self.kind {
            SessionKind::HotSeat { board } => {
                let actor = local_actor(board.state()).ok_or(ClientError::Finished)?;
                let action = match command {
                    ClientCommand::Move { from, to } => GameAction::Move {
                        player: actor,
                        from,
                        to,
                    },
                    ClientCommand::OfferDraw => GameAction::OfferDraw { player: actor },
                    ClientCommand::RespondDraw { accept } => GameAction::RespondDraw {
                        player: actor,
                        accept,
                    },
                    ClientCommand::Resign => GameAction::Resign { player: actor },
                    ClientCommand::Deploy { .. } => return Err(ClientError::WrongMode),
                };
                let transition = board.apply_action(action)?;
                let challenge = transition.challenge;
                self.last_challenge = challenge.map(|result| (result, transition.removed));
                let viewer = local_actor(board.state()).unwrap_or(actor);
                self.view = Some(board.to_player_view(viewer));
                self.status = match board.state() {
                    GameState::Finished(_) => ClientStatus::Finished,
                    _ => ClientStatus::InProgress,
                };
                self.last_error = None;
                Ok(DispatchOutcome {
                    outgoing: None,
                    challenge,
                })
            }
            SessionKind::Network { .. } => Err(ClientError::WrongMode),
        }
    }

    /// Applies a server event to a network session.
    ///
    /// Rejects unsupported versions and views addressed to another player.
    /// Hot-seat sessions return [`ClientError::WrongMode`].
    pub fn receive(&mut self, message: ServerMessage) -> Result<(), ClientError> {
        let SessionKind::Network { player } = &self.kind else {
            return Err(ClientError::WrongMode);
        };
        if message.version != PROTOCOL_VERSION {
            return Err(ClientError::UnsupportedVersion(message.version));
        }
        match message.event {
            ServerEvent::DeploymentRequired => self.status = ClientStatus::DeploymentRequired,
            ServerEvent::SetupAccepted => self.status = ClientStatus::SetupAccepted,
            ServerEvent::WaitingForOpponent => self.status = ClientStatus::WaitingForOpponent,
            ServerEvent::View { view } => {
                if view.viewer != *player {
                    return Err(ClientError::WrongViewer);
                }
                self.status = match &view.state {
                    ViewGameState::Finished(_) => ClientStatus::Finished,
                    _ => ClientStatus::InProgress,
                };
                self.view = Some(view);
            }
            ServerEvent::ChallengeResolved { result, removed } => {
                self.last_challenge = Some((result, removed));
            }
            ServerEvent::CompletedHistory { history } => {
                if history.version != PUBLIC_GAME_HISTORY_VERSION {
                    return Err(ClientError::UnsupportedHistoryVersion(history.version));
                }
                if history.viewer != *player
                    || history.initial_view.viewer != *player
                    || history.final_view.viewer != *player
                    || history
                        .events
                        .iter()
                        .any(|event| event.view.viewer != *player)
                {
                    return Err(ClientError::WrongViewer);
                }
                if !matches!(history.final_view.state, ViewGameState::Finished(_)) {
                    return Err(ClientError::InvalidCompletedHistory);
                }
                self.view = Some(history.final_view.clone());
                self.completed_history = Some(history);
                self.status = ClientStatus::Finished;
            }
            ServerEvent::Error { message } => {
                self.last_error = Some(message);
                self.status = ClientStatus::Failed;
            }
        }
        Ok(())
    }

    fn validate_network_command(
        &self,
        player: Player,
        command: &ClientCommand,
    ) -> Result<(), ClientError> {
        if matches!(command, ClientCommand::Deploy { .. }) {
            return if self.status == ClientStatus::DeploymentRequired {
                Ok(())
            } else {
                Err(ClientError::InvalidState)
            };
        }
        let Some(view) = &self.view else {
            return Err(ClientError::InvalidState);
        };
        match (command, &view.state) {
            (
                ClientCommand::Move { .. },
                ViewGameState::InProgress {
                    turn,
                    pending_draw: None,
                },
            ) if *turn == player => Ok(()),
            (
                ClientCommand::OfferDraw,
                ViewGameState::InProgress {
                    pending_draw: None, ..
                },
            ) => Ok(()),
            (
                ClientCommand::RespondDraw { .. },
                ViewGameState::InProgress {
                    pending_draw: Some(offerer),
                    ..
                },
            ) if *offerer != player => Ok(()),
            (ClientCommand::Resign, ViewGameState::InProgress { .. }) => Ok(()),
            (_, ViewGameState::Finished(_)) => Err(ClientError::Finished),
            _ => Err(ClientError::NotActive),
        }
    }
}

fn local_actor(state: &GameState) -> Option<Player> {
    match state {
        GameState::InProgress {
            turn: _,
            pending_draw: Some(offerer),
            ..
        } => Some(offerer.opponent()),
        GameState::InProgress { turn, .. } => Some(*turn),
        GameState::Setup | GameState::Finished(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gotg_core::{GameRecorder, Position, ROSTER as ARMY};

    fn completed_history(viewer: Player) -> PublicGameHistory {
        let placements = [Player::White, Player::Black]
            .into_iter()
            .flat_map(|owner| {
                deployment(owner)
                    .into_iter()
                    .enumerate()
                    .map(move |(index, item)| PlacedPiece {
                        id: PieceId((index + usize::from(owner == Player::Black) * 21) as u32),
                        owner,
                        piece: item.piece,
                        position: item.position,
                    })
            })
            .collect();
        let mut recorder = GameRecorder::new(placements, Player::White).expect("valid setup");
        recorder
            .apply_action(GameAction::Resign {
                player: viewer.opponent(),
            })
            .expect("resignation finishes the game");
        recorder
            .record()
            .public_history(viewer)
            .expect("valid public history")
    }

    #[test]
    fn startup_modes_parse_and_reject_unknown_values() {
        assert_eq!(
            parse_startup_mode("interactive").expect("interactive mode"),
            ClientStartupMode::Interactive
        );
        assert_eq!(
            parse_startup_mode("create").expect("create mode"),
            ClientStartupMode::CreateRoom
        );
        assert_eq!(
            parse_startup_mode("join").expect("join mode"),
            ClientStartupMode::JoinRoom
        );
        assert!(parse_startup_mode("invalid").is_err());
    }

    #[test]
    fn saved_formation_round_trips_and_validates_for_both_players() {
        for player in [Player::White, Player::Black] {
            let formation = SavedFormation::new("  Opening setup  ", deployment(player), player)
                .expect("valid saved formation");
            let json = serde_json::to_string(&formation).expect("encode formation");
            let decoded: SavedFormation = serde_json::from_str(&json).expect("decode formation");

            assert_eq!(decoded, formation);
            assert_eq!(decoded.name(), "  Opening setup  ");
            assert_eq!(decoded.format_version(), SAVED_FORMATION_FORMAT_VERSION);
            let fields = serde_json::from_str::<serde_json::Value>(&json).expect("JSON object");
            assert_eq!(fields.as_object().expect("formation fields").len(), 3);
            assert_eq!(decoded.pieces().len(), ROSTER.len());
            decoded
                .validate_for(player)
                .expect("formation matches owner");
            assert!(decoded.validate_for(player.opponent()).is_err());
        }
    }

    #[test]
    fn saved_formation_rejects_bad_names_versions_and_deployments() {
        let pieces = deployment(Player::White);
        assert!(matches!(
            SavedFormation::new(" \n ", pieces.clone(), Player::White),
            Err(SavedFormationError::InvalidName)
        ));
        assert!(matches!(
            SavedFormation::new("x".repeat(49), pieces.clone(), Player::White),
            Err(SavedFormationError::InvalidName)
        ));

        let mut wrong_version =
            SavedFormation::new("Opening", pieces.clone(), Player::White).expect("valid formation");
        wrong_version.format_version += 1;
        assert!(matches!(
            wrong_version.validate_for(Player::White),
            Err(SavedFormationError::UnsupportedVersion(_))
        ));

        let mut invalid_roster = pieces;
        invalid_roster.pop();
        assert!(matches!(
            SavedFormation::new("Opening", invalid_roster, Player::White),
            Err(SavedFormationError::InvalidDeployment(
                GameError::InvalidRoster
            ))
        ));

        let mut duplicate_square = deployment(Player::White);
        duplicate_square[1].position = duplicate_square[0].position;
        assert!(matches!(
            SavedFormation::new("Opening", duplicate_square, Player::White),
            Err(SavedFormationError::InvalidDeployment(
                GameError::InvalidSetupPosition
            ))
        ));

        let mut outside_home = deployment(Player::Black);
        outside_home[0].position.row = 4;
        assert!(matches!(
            SavedFormation::new("Opening", outside_home, Player::Black),
            Err(SavedFormationError::InvalidDeployment(
                GameError::InvalidSetupPosition
            ))
        ));
    }

    #[test]
    fn random_deployment_completes_a_valid_army_and_preserves_existing_placements() {
        let mut deployments = [Vec::new(), Vec::new()];
        let original = DeploymentPiece {
            piece: ARMY[0],
            position: Position { row: 0, col: 0 },
        };
        deployments[0].push(original.clone());
        randomize_deployment(&mut deployments, Player::White);

        assert_eq!(deployments[0].len(), ARMY.len());
        assert!(deployments[0].contains(&original));
        assert!(gotg_core::validate_deployment(
            Player::White,
            &deployments[0]
                .iter()
                .map(|piece| (piece.piece, piece.position))
                .collect::<Vec<_>>()
        )
        .is_ok());
    }

    #[test]
    fn deployment_draft_supports_place_move_remove_and_refill() {
        let mut draft = DeploymentDraft::new(Player::White);
        let first = Position { row: 0, col: 0 };
        let second = Position { row: 0, col: 1 };
        let moved = Position { row: 1, col: 1 };
        assert_eq!(draft.place_next(first), Ok(ARMY[0]));
        assert_eq!(draft.place_next(second), Ok(ARMY[1]));
        assert_eq!(draft.next_piece(), Some(ARMY[2]));

        assert_eq!(draft.move_piece(first, moved), Ok(()));
        assert_eq!(draft.pieces()[0].position, moved);
        assert_eq!(
            draft.remove_piece(moved).map(|placed| placed.piece),
            Ok(ARMY[0])
        );
        assert_eq!(draft.next_piece(), Some(ARMY[0]));
        assert_eq!(draft.place_next(Position { row: 2, col: 8 }), Ok(ARMY[0]));

        let preserved = draft.pieces().to_vec();
        draft.fill_randomly();
        assert!(draft.is_complete());
        assert!(preserved.iter().all(|piece| draft.pieces().contains(piece)));
        assert_eq!(draft.finalize().map(|pieces| pieces.len()), Ok(ARMY.len()));
    }

    #[test]
    fn deployment_draft_completion_preserves_existing_pieces_and_rejects_invalid_edits() {
        let fixed = DeploymentPiece {
            piece: ARMY[0],
            position: Position { row: 5, col: 0 },
        };
        let mut draft = DeploymentDraft::from_placements(Player::Black, vec![fixed.clone()])
            .expect("valid partial deployment");
        let mut generated = [Vec::new(), Vec::new()];
        generated[1].push(fixed.clone());
        randomize_deployment(&mut generated, Player::Black);
        draft
            .apply_completion(generated[1].clone())
            .expect("completion preserves fixed placement");
        assert!(draft.is_complete());
        assert!(draft.pieces().contains(&fixed));

        let mut changed = draft.pieces().to_vec();
        let open_square = (5..8)
            .flat_map(|row| (0..9).map(move |col| Position { row, col }))
            .find(|position| {
                draft
                    .pieces()
                    .iter()
                    .all(|placed| placed.position != *position)
            })
            .expect("open Black home square");
        changed[0].position = open_square;
        assert_eq!(
            draft.apply_completion(changed),
            Err(DeploymentDraftError::CompletionChangedExistingPlacement)
        );
        assert_eq!(
            draft.move_piece(Position { row: 4, col: 0 }, open_square),
            Err(DeploymentDraftError::PieceNotFound)
        );
        assert_eq!(
            draft.remove_piece(Position { row: 4, col: 0 }),
            Err(DeploymentDraftError::PieceNotFound)
        );
    }

    #[test]
    fn manual_override_of_automated_piece_is_protected_from_rerolls() {
        let manual_position = Position { row: 0, col: 0 };
        let mut draft = DeploymentDraft::new(Player::White);
        assert_eq!(draft.place_next(manual_position), Ok(ARMY[0]));
        draft.fill_randomly();
        assert!(draft.is_complete());
        assert_eq!(draft.automated_count(), ARMY.len() - 1);
        assert!(draft.can_automate());
        assert!(draft.pieces().contains(&DeploymentPiece {
            piece: ARMY[0],
            position: manual_position
        }));

        let automated = draft
            .pieces()
            .iter()
            .find(|placed| placed.piece != ARMY[0])
            .expect("one automated placement")
            .position;
        let moved_position = (0..3)
            .flat_map(|row| (0..9).map(move |col| Position { row, col }))
            .find(|position| {
                draft
                    .pieces()
                    .iter()
                    .all(|placed| placed.position != *position)
            })
            .expect("six home squares remain open");
        draft
            .move_piece(automated, moved_position)
            .expect("move automated placement");
        assert_eq!(draft.automated_count(), ARMY.len() - 2);
        assert!(!draft.is_automated(moved_position));
        let protected_move = draft
            .pieces()
            .iter()
            .find(|placed| placed.position == moved_position)
            .cloned()
            .expect("moved placement");

        draft.fill_randomly();
        assert!(draft.is_complete());
        assert_eq!(draft.automated_count(), ARMY.len() - 2);
        assert!(draft.pieces().contains(&protected_move));
        assert!(draft
            .pieces()
            .iter()
            .any(|placed| { placed.piece == ARMY[0] && placed.position == manual_position }));

        let protected: Vec<_> = draft
            .pieces()
            .iter()
            .filter(|placed| !draft.is_automated(placed.position))
            .cloned()
            .collect();
        let mut generated = [Vec::new(), Vec::new()];
        generated[0] = protected.clone();
        randomize_deployment(&mut generated, Player::White);
        draft
            .apply_completion(generated[0].clone())
            .expect("smart candidate replaces automated placements");
        assert_eq!(draft.automated_count(), ARMY.len() - protected.len());
        assert!(protected
            .iter()
            .all(|placed| draft.pieces().contains(placed)));

        draft.fill_randomly();
        assert!(draft.is_complete());
        assert_eq!(draft.automated_count(), ARMY.len() - protected.len());
        assert!(protected
            .iter()
            .all(|placed| draft.pieces().contains(placed)));

        draft
            .remove_piece(moved_position)
            .expect("remove protected placement");
        assert_eq!(draft.automated_count(), ARMY.len() - 2);
        assert_eq!(draft.next_piece(), Some(protected_move.piece));
    }

    #[test]
    fn deployment_draft_finalize_rejects_incomplete_or_invalid_deployments() {
        let draft = DeploymentDraft::new(Player::White);
        assert!(matches!(
            draft.finalize(),
            Err(DeploymentDraftError::InvalidCompleteDeployment(_))
        ));
        assert_eq!(
            DeploymentDraft::from_placements(
                Player::White,
                vec![DeploymentPiece {
                    piece: ARMY[0],
                    position: Position { row: 3, col: 0 },
                }]
            ),
            Err(DeploymentDraftError::OutsideHome)
        );
    }

    #[test]
    fn rng_injected_random_deployment_completes_a_valid_army() {
        use rand::{rngs::StdRng, SeedableRng};

        let mut deployments = [Vec::new(), Vec::new()];
        let original = DeploymentPiece {
            piece: ARMY[0],
            position: Position { row: 0, col: 0 },
        };
        deployments[0].push(original.clone());
        let mut rng = StdRng::seed_from_u64(17);
        randomize_deployment_with_rng(&mut deployments, Player::White, &mut rng);

        assert_eq!(deployments[0].len(), ARMY.len());
        assert_eq!(deployments[0][0], original);
        assert!(gotg_core::validate_deployment(
            Player::White,
            &deployments[0]
                .iter()
                .map(|piece| (piece.piece, piece.position))
                .collect::<Vec<_>>()
        )
        .is_ok());
    }

    #[test]
    fn same_seed_produces_valid_deployments_and_preserves_existing_pieces() {
        use rand::{rngs::StdRng, SeedableRng};
        use std::collections::BTreeSet;

        for player in [Player::White, Player::Black] {
            let start_row = if player == Player::White { 0 } else { 5 };
            let opponent = player.opponent();
            let opponent_start = if opponent == Player::White { 0 } else { 5 };
            let existing = vec![
                DeploymentPiece {
                    piece: ARMY[0],
                    position: Position {
                        row: start_row,
                        col: 0,
                    },
                },
                DeploymentPiece {
                    piece: ARMY[12],
                    position: Position {
                        row: start_row + 1,
                        col: 8,
                    },
                },
            ];
            let opponent_existing = vec![DeploymentPiece {
                piece: ARMY[0],
                position: Position {
                    row: opponent_start,
                    col: 0,
                },
            }];
            let mut first = [Vec::new(), Vec::new()];
            let mut second = [Vec::new(), Vec::new()];
            let player_index = usize::from(player == Player::Black);
            let opponent_index = usize::from(opponent == Player::Black);
            first[player_index] = existing.clone();
            second[player_index] = existing.clone();
            first[opponent_index] = opponent_existing.clone();
            second[opponent_index] = opponent_existing.clone();

            let mut first_rng = StdRng::seed_from_u64(0x5A1_2026);
            let mut second_rng = StdRng::seed_from_u64(0x5A1_2026);
            randomize_deployment_with_rng(&mut first, player, &mut first_rng);
            randomize_deployment_with_rng(&mut second, player, &mut second_rng);

            let army = &first[player_index];
            assert_eq!(army, &second[player_index]);
            assert_eq!(&army[..existing.len()], existing.as_slice());
            assert_eq!(first[opponent_index], opponent_existing);
            assert_eq!(second[opponent_index], first[opponent_index]);
            assert_eq!(army.len(), ARMY.len());
            assert!(gotg_core::validate_deployment(
                player,
                &army
                    .iter()
                    .map(|piece| (piece.piece, piece.position))
                    .collect::<Vec<_>>()
            )
            .is_ok());

            let squares: BTreeSet<_> = army.iter().map(|piece| piece.position).collect();
            assert_eq!(squares.len(), ARMY.len());
            assert!(army[existing.len()..].iter().all(|piece| {
                piece.position.row >= start_row && piece.position.row < start_row + 3
            }));
        }
    }

    fn deployment(owner: Player) -> Vec<DeploymentPiece> {
        ARMY.iter()
            .enumerate()
            .map(|(index, piece)| DeploymentPiece {
                piece: *piece,
                position: Position {
                    row: (if owner == Player::White { 0 } else { 5 }) + (index / 7) as u8,
                    col: (index % 7) as u8,
                },
            })
            .collect()
    }

    #[test]
    fn legal_move_helper_delegates_core_guidance_for_all_sources_and_destinations() {
        let mut placements = Vec::with_capacity(42);
        for (owner, army) in [
            (Player::White, deployment(Player::White)),
            (Player::Black, deployment(Player::Black)),
        ] {
            for (index, item) in army.into_iter().enumerate() {
                placements.push(PlacedPiece {
                    id: PieceId((index + usize::from(owner == Player::Black) * 21) as u32),
                    owner,
                    piece: item.piece,
                    position: item.position,
                });
            }
        }
        let mut board = BoardState::setup(placements, Player::White).expect("valid setup");
        let white_view = board.to_player_view(Player::White);

        assert!(is_legal_move_destination(
            &white_view,
            Position { row: 0, col: 6 },
            Position { row: 0, col: 7 },
        ));
        assert!(!is_legal_move_destination(
            &white_view,
            Position { row: 0, col: 6 },
            Position { row: 0, col: 5 },
        ));
        assert!(!is_legal_move_destination(
            &white_view,
            Position { row: 5, col: 0 },
            Position { row: 5, col: 1 },
        ));

        for piece in white_view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::White)
        {
            let core_destinations = white_view.legal_move_destinations(piece.position);
            for row in 0..gotg_core::ROWS {
                for col in 0..gotg_core::COLS {
                    let to = Position { row, col };
                    assert_eq!(
                        is_legal_move_destination(&white_view, piece.position, to),
                        core_destinations
                            .iter()
                            .any(|destination| destination.position == to),
                        "guidance for {:?} -> {to:?}",
                        piece.position
                    );
                }
            }
        }

        board
            .apply_action(GameAction::Move {
                player: Player::White,
                from: Position { row: 0, col: 6 },
                to: Position { row: 0, col: 7 },
            })
            .expect("white move");
        let wrong_turn = board.to_player_view(Player::White);
        assert!(!is_legal_move_destination(
            &wrong_turn,
            Position { row: 0, col: 7 },
            Position { row: 0, col: 8 },
        ));

        board
            .apply_action(GameAction::OfferDraw {
                player: Player::Black,
            })
            .expect("black draw offer");
        let pending_draw = board.to_player_view(Player::Black);
        assert!(!is_legal_move_destination(
            &pending_draw,
            Position { row: 5, col: 6 },
            Position { row: 5, col: 7 },
        ));
    }

    #[test]
    fn hotseat_dispatch_returns_only_a_redacted_view_and_switches_players() {
        let mut session = ClientSession::hot_seat(
            deployment(Player::White),
            deployment(Player::Black),
            Player::White,
        )
        .expect("valid setup");
        assert_eq!(session.displayed_player(), Some(Player::White));
        let outcome = session
            .dispatch(ClientCommand::Move {
                from: Position { row: 0, col: 6 },
                to: Position { row: 0, col: 7 },
            })
            .expect("legal move");
        assert_eq!(outcome.outgoing, None);
        assert_eq!(session.displayed_player(), Some(Player::Black));
        let view = session.view().expect("current player view");
        assert!(view
            .pieces
            .iter()
            .filter(|piece| piece.owner == Player::White)
            .all(|piece| matches!(piece.piece, gotg_core::MaskedPiece::Hidden { .. })));
    }

    #[test]
    fn hotseat_draw_uses_opponent_view_and_returns_to_offerers_turn_on_rejection() {
        let mut session = ClientSession::hot_seat(
            deployment(Player::White),
            deployment(Player::Black),
            Player::White,
        )
        .expect("valid setup");
        session
            .dispatch(ClientCommand::OfferDraw)
            .expect("offer draw");
        assert_eq!(session.displayed_player(), Some(Player::Black));
        session
            .dispatch(ClientCommand::RespondDraw { accept: false })
            .expect("reject draw");
        assert_eq!(session.displayed_player(), Some(Player::White));
    }

    #[test]
    fn hotseat_resignation_finishes_the_match_with_a_public_result() {
        let mut session = ClientSession::hot_seat(
            deployment(Player::White),
            deployment(Player::Black),
            Player::White,
        )
        .expect("valid setup");
        session
            .dispatch(ClientCommand::Resign)
            .expect("resign from hot-seat");

        assert_eq!(session.status(), ClientStatus::Finished);
        assert_eq!(
            session.view().map(|view| &view.state),
            Some(&ViewGameState::Finished(
                gotg_core::GameOverReason::Resigned {
                    player: Player::White
                }
            ))
        );
        assert!(session.dispatch(ClientCommand::Resign).is_err());
    }

    #[test]
    fn network_resignation_is_allowed_during_any_active_turn() {
        let mut session = ClientSession::network(Player::Black);
        let board = BoardState::setup(
            deployment(Player::White)
                .into_iter()
                .chain(deployment(Player::Black))
                .enumerate()
                .map(|(index, item)| PlacedPiece {
                    id: PieceId(index as u32),
                    owner: if index < 21 {
                        Player::White
                    } else {
                        Player::Black
                    },
                    piece: item.piece,
                    position: item.position,
                })
                .collect(),
            Player::White,
        )
        .expect("valid setup");
        session
            .receive(ServerMessage::new(ServerEvent::View {
                view: board.to_player_view(Player::Black),
            }))
            .expect("receive active view");

        let outcome = session
            .dispatch(ClientCommand::Resign)
            .expect("off-turn player may resign");
        assert_eq!(
            outcome.outgoing.as_ref().map(|message| message.version),
            Some(PROTOCOL_VERSION)
        );
        assert_eq!(
            outcome.outgoing.map(|message| message.command),
            Some(ClientCommand::Resign)
        );
    }

    #[test]
    fn network_session_builds_versioned_commands_and_rejects_wrong_views() {
        let mut session = ClientSession::network(Player::Black);
        session
            .receive(ServerMessage::new(ServerEvent::DeploymentRequired))
            .expect("deployment prompt");
        let army = ARMY
            .iter()
            .enumerate()
            .map(|(index, piece)| gotg_protocol::DeploymentPiece {
                piece: *piece,
                position: Position {
                    row: 5 + (index / 7) as u8,
                    col: (index % 7) as u8,
                },
            })
            .collect();
        let result = session
            .dispatch(ClientCommand::Deploy { pieces: army })
            .expect("deployment command");
        assert_eq!(
            result.outgoing.as_ref().map(|message| message.version),
            Some(PROTOCOL_VERSION)
        );
        let mut placements = Vec::new();
        for (owner, army) in [
            (Player::White, deployment(Player::White)),
            (Player::Black, deployment(Player::Black)),
        ] {
            for (index, piece) in army.into_iter().enumerate() {
                placements.push(PlacedPiece {
                    id: PieceId((index + usize::from(owner == Player::Black) * 21) as u32),
                    owner,
                    piece: piece.piece,
                    position: piece.position,
                });
            }
        }
        let board = BoardState::setup(placements, Player::White).expect("board setup");
        let wrong = ServerMessage::new(ServerEvent::View {
            view: board.to_player_view(Player::White),
        });
        assert_eq!(session.receive(wrong), Err(ClientError::WrongViewer));
    }

    #[test]
    fn network_session_accepts_only_its_valid_completed_history() {
        let history = completed_history(Player::Black);
        let mut session = ClientSession::network(Player::Black);
        session
            .receive(ServerMessage::new(ServerEvent::CompletedHistory {
                history: history.clone(),
            }))
            .expect("receive matching completed history");
        assert_eq!(session.status(), ClientStatus::Finished);
        assert_eq!(session.completed_history(), Some(&history));
        assert_eq!(session.view(), Some(&history.final_view));

        let mut wrong_viewer = ClientSession::network(Player::Black);
        assert_eq!(
            wrong_viewer.receive(ServerMessage::new(ServerEvent::CompletedHistory {
                history: completed_history(Player::White),
            })),
            Err(ClientError::WrongViewer)
        );

        let mut unsupported = history.clone();
        unsupported.version += 1;
        assert_eq!(
            ClientSession::network(Player::Black).receive(ServerMessage::new(
                ServerEvent::CompletedHistory {
                    history: unsupported,
                },
            )),
            Err(ClientError::UnsupportedHistoryVersion(
                PUBLIC_GAME_HISTORY_VERSION + 1
            ))
        );

        let mut incomplete = history;
        incomplete.final_view.state = ViewGameState::InProgress {
            turn: Player::White,
            pending_draw: None,
        };
        assert_eq!(
            ClientSession::network(Player::Black).receive(ServerMessage::new(
                ServerEvent::CompletedHistory {
                    history: incomplete
                },
            )),
            Err(ClientError::InvalidCompletedHistory)
        );
    }

    #[test]
    fn hotseat_piece_ids_do_not_depend_on_hidden_ranks() {
        let black = deployment(Player::Black);
        // Same squares and same submission order, with the ranks reassigned.
        let mut shifted = black.clone();
        for (index, piece) in shifted.iter_mut().enumerate() {
            piece.piece = black[(index + 3) % black.len()].piece;
        }
        // Same army again, submitted in a different order.
        let mut reordered = black.clone();
        reordered.reverse();

        let white_view = |black| {
            ClientSession::hot_seat(deployment(Player::White), black, Player::White)
                .expect("valid setup")
                .view()
                .cloned()
        };
        let expected = white_view(black);
        assert_eq!(white_view(shifted), expected);
        assert_eq!(white_view(reordered), expected);
    }
}
