use gotg_core::{
    BoardState, ChallengeResult, GameError, GameState, Piece, PieceId, PlacedPiece, Player,
    PlayerView, Position, ViewGameState, ROSTER,
};
use gotg_protocol::{
    ClientCommand, ClientMessage, DeploymentPiece, ServerEvent, ServerMessage, PROTOCOL_VERSION,
};
use rand::seq::SliceRandom;
use rand::thread_rng;
use std::collections::BTreeSet;
use thiserror::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeploymentError {
    OutsideHome,
    Occupied,
    Complete,
}

/// Shared hot-seat setup data used by the terminal, desktop, and browser frontends.
pub struct HotSeatSetup {
    pub first_player: Player,
    pub deployments: [Vec<DeploymentPiece>; 2],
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
pub fn randomize_deployment(deployments: &mut [Vec<DeploymentPiece>; 2], player: Player) {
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
    let mut rng = thread_rng();
    remaining_pieces.shuffle(&mut rng);
    open_squares.shuffle(&mut rng);
    army.extend(
        remaining_pieces
            .into_iter()
            .zip(open_squares)
            .map(|(piece, position)| DeploymentPiece { piece, position }),
    );
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientMode {
    HotSeat,
    Network,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClientStatus {
    Connecting,
    DeploymentRequired,
    SetupAccepted,
    WaitingForOpponent,
    InProgress,
    Finished,
    Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DispatchOutcome {
    pub outgoing: Option<ClientMessage>,
    pub challenge: Option<ChallengeResult>,
}

#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum ClientError {
    #[error("action is not available in this client mode")]
    WrongMode,
    #[error("the active player cannot perform this action")]
    NotActive,
    #[error("the game has finished")]
    Finished,
    #[error("action is invalid in the current setup or connection state")]
    InvalidState,
    #[error("server sent a player view for the wrong player")]
    WrongViewer,
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u16),
    #[error("game rule rejected the action: {0}")]
    Game(#[from] GameError),
}

enum SessionKind {
    HotSeat { board: BoardState },
    Network { player: Player },
}

/// Shared interaction state for the local terminal, native desktop, and browser clients.
/// The complete board stays private to this adapter; callers can only read redacted `PlayerView`s.
pub struct ClientSession {
    kind: SessionKind,
    view: Option<PlayerView>,
    status: ClientStatus,
    last_challenge: Option<(ChallengeResult, Vec<PieceId>)>,
    last_error: Option<String>,
}

impl ClientSession {
    pub fn hot_seat(
        white: Vec<DeploymentPiece>,
        black: Vec<DeploymentPiece>,
        first_player: Player,
    ) -> Result<Self, ClientError> {
        let mut placements = Vec::with_capacity(42);
        for (owner, army) in [(Player::White, white), (Player::Black, black)] {
            for (index, piece) in army.into_iter().enumerate() {
                placements.push(PlacedPiece {
                    id: PieceId((index + usize::from(owner == Player::Black) * 21) as u32),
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
            last_error: None,
        })
    }

    pub fn network(player: Player) -> Self {
        Self {
            kind: SessionKind::Network { player },
            view: None,
            status: ClientStatus::Connecting,
            last_challenge: None,
            last_error: None,
        }
    }

    pub fn mode(&self) -> ClientMode {
        match &self.kind {
            SessionKind::HotSeat { .. } => ClientMode::HotSeat,
            SessionKind::Network { .. } => ClientMode::Network,
        }
    }

    pub fn status(&self) -> ClientStatus {
        self.status
    }

    pub fn view(&self) -> Option<&PlayerView> {
        self.view.as_ref()
    }

    pub fn displayed_player(&self) -> Option<Player> {
        self.view.as_ref().map(|view| view.viewer)
    }

    pub fn last_challenge(&self) -> Option<&(ChallengeResult, Vec<PieceId>)> {
        self.last_challenge.as_ref()
    }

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
                let before: BTreeSet<_> = board.pieces().map(|piece| piece.id).collect();
                let challenge = match command {
                    ClientCommand::Move { from, to } => board.move_piece(actor, from, to)?,
                    ClientCommand::OfferDraw => {
                        board.offer_draw(actor)?;
                        None
                    }
                    ClientCommand::RespondDraw { accept } => {
                        board.respond_draw(actor, accept)?;
                        None
                    }
                    ClientCommand::Deploy { .. } => return Err(ClientError::WrongMode),
                };
                let removed: Vec<_> = before
                    .difference(&board.pieces().map(|piece| piece.id).collect())
                    .copied()
                    .collect();
                self.last_challenge = challenge.map(|result| (result, removed));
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
    use gotg_core::{Position, ROSTER as ARMY};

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
}
