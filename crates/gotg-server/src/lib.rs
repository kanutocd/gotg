use gotg_core::{validate_deployment, BoardState, GameError, PieceId, PlacedPiece, Player};
use gotg_protocol::{
    ClientCommand, ClientMessage, CreateRoomRequest, DeploymentPiece, RoomCredentials, ServerEvent,
    PROTOCOL_VERSION,
};
use rand::{rngs::OsRng, RngCore};
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc::Sender;

const MAX_ROOMS: usize = 1024;
const ROOM_IDLE_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Debug, Error)]
pub enum RoomError {
    #[error("room was not found")]
    NotFound,
    #[error("room already has two players")]
    Full,
    #[error("invalid reconnect token")]
    InvalidToken,
    #[error("invalid deployment: {0}")]
    InvalidDeployment(GameError),
    #[error("random token generation failed")]
    Random,
    #[error("unsupported protocol version")]
    UnsupportedVersion,
}

#[derive(Default)]
pub struct RoomManager {
    rooms: HashMap<String, Room>,
}

struct Room {
    first_player: Player,
    tokens: [Option<String>; 2],
    deployments: [Option<Vec<DeploymentPiece>>; 2],
    board: Option<BoardState>,
    connections: [Option<Sender<ServerEvent>>; 2],
    generations: [u64; 2],
    last_activity: Instant,
}

fn index(player: Player) -> usize {
    match player {
        Player::White => 0,
        Player::Black => 1,
    }
}

fn secure_token(bytes: usize) -> Result<String, RoomError> {
    let mut random = vec![0_u8; bytes];
    OsRng
        .try_fill_bytes(&mut random)
        .map_err(|_| RoomError::Random)?;
    let mut token = String::with_capacity(bytes * 2);
    for byte in random {
        use std::fmt::Write as _;
        write!(&mut token, "{byte:02x}").map_err(|_| RoomError::Random)?;
    }
    Ok(token)
}

impl RoomManager {
    fn remove_idle_rooms(&mut self) {
        let now = Instant::now();
        self.rooms
            .retain(|_, room| now.duration_since(room.last_activity) < ROOM_IDLE_TTL);
    }

    pub fn create(&mut self, request: CreateRoomRequest) -> Result<RoomCredentials, RoomError> {
        self.remove_idle_rooms();
        if request.version != PROTOCOL_VERSION {
            return Err(RoomError::UnsupportedVersion);
        }
        if self.rooms.len() >= MAX_ROOMS {
            return Err(RoomError::Full);
        }
        const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let code = loop {
            let mut bytes = [0_u8; 6];
            OsRng
                .try_fill_bytes(&mut bytes)
                .map_err(|_| RoomError::Random)?;
            let candidate: String = bytes
                .iter()
                .map(|byte| ALPHABET[usize::from(byte & 31)] as char)
                .collect();
            if !self.rooms.contains_key(&candidate) {
                break candidate;
            }
        };
        let token = secure_token(32)?;
        let mut tokens = [None, None];
        tokens[index(Player::White)] = Some(token.clone());
        self.rooms.insert(
            code.clone(),
            Room {
                first_player: request.first_player,
                tokens,
                deployments: [None, None],
                board: None,
                connections: [None, None],
                generations: [0, 0],
                last_activity: Instant::now(),
            },
        );
        Ok(RoomCredentials {
            version: PROTOCOL_VERSION,
            room_code: code,
            player: Player::White,
            reconnect_token: token,
        })
    }

    pub fn join(&mut self, code: &str) -> Result<RoomCredentials, RoomError> {
        self.remove_idle_rooms();
        let room = self.rooms.get_mut(code).ok_or(RoomError::NotFound)?;
        if room.tokens[index(Player::Black)].is_some() {
            return Err(RoomError::Full);
        }
        let token = secure_token(32)?;
        room.tokens[index(Player::Black)] = Some(token.clone());
        room.last_activity = Instant::now();
        Ok(RoomCredentials {
            version: PROTOCOL_VERSION,
            room_code: code.to_owned(),
            player: Player::Black,
            reconnect_token: token,
        })
    }

    pub fn room_codes(&mut self) -> Vec<String> {
        self.remove_idle_rooms();
        let mut codes: Vec<_> = self.rooms.keys().cloned().collect();
        codes.sort();
        codes
    }

    pub fn connect(
        &mut self,
        code: &str,
        token: &str,
        sender: Sender<ServerEvent>,
    ) -> Result<(Player, u64, ServerEvent), RoomError> {
        self.remove_idle_rooms();
        let room = self.rooms.get_mut(code).ok_or(RoomError::NotFound)?;
        let player = room
            .tokens
            .iter()
            .position(|candidate| candidate.as_deref() == Some(token))
            .map(|i| if i == 0 { Player::White } else { Player::Black })
            .ok_or(RoomError::InvalidToken)?;
        let player_index = index(player);
        room.generations[player_index] = room.generations[player_index].wrapping_add(1);
        let generation = room.generations[player_index];
        room.connections[player_index] = Some(sender);
        room.last_activity = Instant::now();
        let initial = match &room.board {
            Some(board) => ServerEvent::View {
                view: board.to_player_view(player),
            },
            None if room.deployments[player_index].is_some() => ServerEvent::SetupAccepted,
            None if room.deployments[index(player.opponent())].is_some() => {
                ServerEvent::WaitingForOpponent
            }
            None => ServerEvent::DeploymentRequired,
        };
        Ok((player, generation, initial))
    }

    pub fn disconnect(&mut self, code: &str, player: Player, generation: u64) {
        if let Some(room) = self.rooms.get_mut(code) {
            let i = index(player);
            if room.generations[i] == generation {
                room.connections[i] = None;
            }
        }
    }

    pub fn submit(
        &mut self,
        code: &str,
        player: Player,
        generation: u64,
        message: ClientMessage,
    ) -> Result<[Option<Vec<ServerEvent>>; 2], RoomError> {
        self.remove_idle_rooms();
        let room = self.rooms.get_mut(code).ok_or(RoomError::NotFound)?;
        if room.generations[index(player)] != generation
            || room.connections[index(player)].is_none()
        {
            return Err(RoomError::InvalidToken);
        }
        room.last_activity = Instant::now();
        if message.version != PROTOCOL_VERSION {
            return Ok(error_for(
                player,
                format!("unsupported protocol version {}", message.version),
            ));
        }
        match message.command {
            ClientCommand::Deploy { pieces } => {
                if room.board.is_some() || room.deployments[index(player)].is_some() {
                    return Ok(error_for(player, "deployment is not accepted".into()));
                }
                let army: Vec<_> = pieces
                    .iter()
                    .map(|item| (item.piece, item.position))
                    .collect();
                if let Err(error) = validate_deployment(player, &army) {
                    return Ok(error_for(player, error.to_string()));
                }
                room.deployments[index(player)] = Some(pieces);
                if room.deployments.iter().any(Option::is_none) {
                    let mut events = [None, None];
                    events[index(player)] = Some(vec![ServerEvent::SetupAccepted]);
                    events[index(player.opponent())] = Some(vec![ServerEvent::WaitingForOpponent]);
                    return Ok(events);
                }
                let mut occupied_ids = BTreeSet::new();
                let mut placements = Vec::with_capacity(42);
                for owner in [Player::White, Player::Black] {
                    let deployment = room.deployments[index(owner)]
                        .as_ref()
                        .ok_or(RoomError::NotFound)?;
                    for item in deployment {
                        let id = loop {
                            let mut bytes = [0_u8; 4];
                            OsRng
                                .try_fill_bytes(&mut bytes)
                                .map_err(|_| RoomError::Random)?;
                            let candidate = PieceId(u32::from_le_bytes(bytes));
                            if occupied_ids.insert(candidate) {
                                break candidate;
                            }
                        };
                        placements.push(PlacedPiece {
                            id,
                            owner,
                            piece: item.piece,
                            position: item.position,
                        });
                    }
                }
                room.board = Some(
                    BoardState::setup(placements, room.first_player)
                        .map_err(RoomError::InvalidDeployment)?,
                );
                let board = room.board.as_ref().ok_or(RoomError::NotFound)?;
                Ok([
                    Some(vec![ServerEvent::View {
                        view: board.to_player_view(Player::White),
                    }]),
                    Some(vec![ServerEvent::View {
                        view: board.to_player_view(Player::Black),
                    }]),
                ])
            }
            command => {
                let Some(board) = room.board.as_mut() else {
                    return Ok(error_for(
                        player,
                        "both players must deploy before play".into(),
                    ));
                };
                let before: BTreeSet<_> = board.pieces().map(|piece| piece.id).collect();
                let challenge = match command {
                    ClientCommand::Move { from, to } => board.move_piece(player, from, to),
                    ClientCommand::OfferDraw => board.offer_draw(player).map(|()| None),
                    ClientCommand::RespondDraw { accept } => {
                        board.respond_draw(player, accept).map(|()| None)
                    }
                    ClientCommand::Deploy { .. } => {
                        return Ok(error_for(player, "deployment is already handled".into()));
                    }
                };
                let result = match challenge {
                    Ok(result) => result,
                    Err(error) => return Ok(error_for(player, error.to_string())),
                };
                let removed: Vec<_> = before
                    .difference(&board.pieces().map(|piece| piece.id).collect())
                    .copied()
                    .collect();
                let mut messages = [Some(Vec::new()), Some(Vec::new())];
                for recipient in [Player::White, Player::Black] {
                    let events = messages[index(recipient)]
                        .as_mut()
                        .ok_or(RoomError::NotFound)?;
                    if let Some(result) = result {
                        events.push(ServerEvent::ChallengeResolved {
                            result,
                            removed: removed.clone(),
                        });
                    }
                    events.push(ServerEvent::View {
                        view: board.to_player_view(recipient),
                    });
                }
                Ok(messages)
            }
        }
    }

    pub fn send_events(&mut self, code: &str, messages: [Option<Vec<ServerEvent>>; 2]) {
        let Some(room) = self.rooms.get_mut(code) else {
            return;
        };
        for (i, events) in messages.into_iter().enumerate() {
            let (Some(sender), Some(events)) = (&room.connections[i], events) else {
                continue;
            };
            let failed = events
                .into_iter()
                .any(|event| sender.try_send(event).is_err());
            if failed {
                room.connections[i] = None;
                room.generations[i] = room.generations[i].wrapping_add(1);
            }
        }
    }
}

fn error_for(player: Player, message: String) -> [Option<Vec<ServerEvent>>; 2] {
    let mut events = [None, None];
    events[index(player)] = Some(vec![ServerEvent::Error { message }]);
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use gotg_core::{Piece, Position};
    use gotg_protocol::{CreateRoomRequest, DeploymentPiece, PROTOCOL_VERSION};
    use tokio::sync::mpsc::channel;

    const ARMY: [Piece; 21] = [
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

    fn deployment(player: Player) -> Vec<DeploymentPiece> {
        ARMY.iter()
            .enumerate()
            .map(|(i, piece)| DeploymentPiece {
                piece: *piece,
                position: Position {
                    row: if player == Player::White {
                        (i / 7) as u8
                    } else {
                        5 + (i / 7) as u8
                    },
                    col: (i % 7) as u8,
                },
            })
            .collect()
    }

    fn message(command: ClientCommand) -> ClientMessage {
        ClientMessage {
            version: PROTOCOL_VERSION,
            command,
        }
    }

    #[test]
    fn room_codes_join_tokens_and_reconnect_generations_work() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::Black,
            })
            .expect("create room");
        let black = manager.join(&white.room_code).expect("join room");
        assert_eq!(white.player, Player::White);
        assert_eq!(black.player, Player::Black);
        assert_ne!(white.reconnect_token, black.reconnect_token);
        assert_eq!(
            manager
                .join(&white.room_code)
                .err()
                .as_ref()
                .map(|e| e.to_string()),
            Some("room already has two players".into())
        );
        assert_eq!(manager.room_codes(), vec![white.room_code.clone()]);

        let (sender1, _receiver1) = channel(64);
        let (_, generation1, _) = manager
            .connect(&white.room_code, &white.reconnect_token, sender1)
            .expect("first connection");
        let (sender2, _receiver2) = channel(64);
        let (_, generation2, _) = manager
            .connect(&white.room_code, &white.reconnect_token, sender2)
            .expect("reconnect");
        assert!(generation2 > generation1);
        manager.disconnect(&white.room_code, Player::White, generation1);
        assert_eq!(
            manager
                .submit(
                    &white.room_code,
                    Player::White,
                    generation1,
                    message(ClientCommand::OfferDraw)
                )
                .err()
                .map(|e| e.to_string()),
            Some("invalid reconnect token".into())
        );
        assert!(manager
            .submit(
                &white.room_code,
                Player::White,
                generation2,
                message(ClientCommand::OfferDraw)
            )
            .is_ok());
        assert_eq!(
            manager
                .connect(&white.room_code, "wrong-token", channel(64).0)
                .err()
                .map(|e| e.to_string()),
            Some("invalid reconnect token".into())
        );
    }

    #[test]
    fn room_creation_rejects_unsupported_protocol_versions() {
        let mut manager = RoomManager::default();
        assert!(matches!(
            manager.create(CreateRoomRequest {
                version: 99,
                first_player: Player::White
            }),
            Err(RoomError::UnsupportedVersion)
        ));
        assert!(manager.room_codes().is_empty());
    }

    #[test]
    fn inactive_rooms_expire_and_do_not_accumulate() {
        let mut manager = RoomManager::default();
        let room = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .expect("create room");
        if let Some(stored) = manager.rooms.get_mut(&room.room_code) {
            stored.last_activity = Instant::now() - ROOM_IDLE_TTL - Duration::from_secs(1);
        }
        assert!(manager.room_codes().is_empty());
    }

    #[test]
    fn matchmaking_deployment_starts_game_and_commands_broadcast_redacted_views() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .expect("create room");
        let black = manager.join(&white.room_code).expect("join room");
        let (white_sender, mut white_events) = channel(64);
        let (black_sender, mut black_events) = channel(64);
        let (white_player, white_generation, white_initial) = manager
            .connect(&white.room_code, &white.reconnect_token, white_sender)
            .expect("white connection");
        let (black_player, black_generation, black_initial) = manager
            .connect(&black.room_code, &black.reconnect_token, black_sender)
            .expect("black connection");
        assert_eq!(white_initial, ServerEvent::DeploymentRequired);
        assert_eq!(black_initial, ServerEvent::DeploymentRequired);
        assert_eq!(white_player, Player::White);
        assert_eq!(black_player, Player::Black);

        let waiting = manager
            .submit(
                &white.room_code,
                white_player,
                white_generation,
                message(ClientCommand::Deploy {
                    pieces: deployment(Player::White),
                }),
            )
            .expect("white deployment");
        manager.send_events(&white.room_code, waiting);
        assert_eq!(
            white_events.try_recv().expect("white ack"),
            ServerEvent::SetupAccepted
        );
        assert_eq!(
            black_events.try_recv().expect("waiting notice"),
            ServerEvent::WaitingForOpponent
        );

        let started = manager
            .submit(
                &white.room_code,
                black_player,
                black_generation,
                message(ClientCommand::Deploy {
                    pieces: deployment(Player::Black),
                }),
            )
            .expect("black deployment");
        manager.send_events(&white.room_code, started);
        let white_view = white_events.try_recv().expect("white view");
        let black_view = black_events.try_recv().expect("black view");
        assert!(
            matches!(white_view,ServerEvent::View{view} if view.viewer==Player::White && view.pieces.iter().filter(|p|p.owner==Player::Black).all(|p|matches!(p.piece,gotg_core::MaskedPiece::Hidden{..})))
        );
        assert!(
            matches!(black_view,ServerEvent::View{view} if view.viewer==Player::Black && view.pieces.iter().filter(|p|p.owner==Player::White).all(|p|matches!(p.piece,gotg_core::MaskedPiece::Hidden{..})))
        );

        let moved = manager
            .submit(
                &white.room_code,
                white_player,
                white_generation,
                message(ClientCommand::Move {
                    from: Position { row: 0, col: 6 },
                    to: Position { row: 0, col: 7 },
                }),
            )
            .expect("valid move");
        manager.send_events(&white.room_code, moved);
        assert!(
            matches!(white_events.try_recv().expect("white updated view"),ServerEvent::View{view} if matches!(view.state,gotg_protocol::ViewGameState::InProgress{turn:Player::Black,..}))
        );
        assert!(
            matches!(black_events.try_recv().expect("black updated view"),ServerEvent::View{view} if matches!(view.state,gotg_protocol::ViewGameState::InProgress{turn:Player::Black,..}))
        );

        let (sender, mut reconnect_events) = channel(64);
        let (_, new_generation, initial) = manager
            .connect(&white.room_code, &white.reconnect_token, sender)
            .expect("reconnect to active game");
        assert!(
            matches!(initial,ServerEvent::View{view} if matches!(view.state,gotg_protocol::ViewGameState::InProgress{turn:Player::Black,..}))
        );
        assert!(new_generation > white_generation);
        assert!(matches!(
            manager.submit(
                &white.room_code,
                Player::White,
                white_generation,
                message(ClientCommand::OfferDraw)
            ),
            Err(RoomError::InvalidToken)
        ));
        assert!(reconnect_events.try_recv().is_err());
    }

    #[test]
    fn bad_deployment_is_rejected_without_consuming_the_setup_slot() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .expect("create room");
        let (sender, mut receiver) = channel(64);
        let (_, generation, _) = manager
            .connect(&white.room_code, &white.reconnect_token, sender)
            .expect("connect");
        let mut invalid = deployment(Player::White);
        invalid.pop();
        let events = manager
            .submit(
                &white.room_code,
                Player::White,
                generation,
                message(ClientCommand::Deploy { pieces: invalid }),
            )
            .expect("command error is an event");
        manager.send_events(&white.room_code, events);
        assert!(matches!(
            receiver.try_recv().expect("error event"),
            ServerEvent::Error { .. }
        ));
        let events = manager
            .submit(
                &white.room_code,
                Player::White,
                generation,
                message(ClientCommand::Deploy {
                    pieces: deployment(Player::White),
                }),
            )
            .expect("valid retry");
        manager.send_events(&white.room_code, events);
        assert_eq!(
            receiver.try_recv().expect("setup accepted"),
            ServerEvent::SetupAccepted
        );
    }

    #[test]
    fn full_outbound_queue_disconnects_slow_client_and_invalidates_its_session() {
        let mut manager = RoomManager::default();
        let white = manager
            .create(CreateRoomRequest {
                version: PROTOCOL_VERSION,
                first_player: Player::White,
            })
            .expect("create room");
        let (sender, _receiver) = channel(1);
        let (_, generation, _) = manager
            .connect(&white.room_code, &white.reconnect_token, sender)
            .expect("connect");
        manager.send_events(
            &white.room_code,
            [
                Some(vec![
                    ServerEvent::SetupAccepted,
                    ServerEvent::WaitingForOpponent,
                ]),
                None,
            ],
        );
        assert_eq!(
            manager
                .submit(
                    &white.room_code,
                    Player::White,
                    generation,
                    message(ClientCommand::OfferDraw),
                )
                .err()
                .map(|error| error.to_string()),
            Some("invalid reconnect token".into())
        );
    }
}
