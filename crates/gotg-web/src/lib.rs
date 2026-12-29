//! WebAssembly bindings for the reusable GotG browser game session.
//!
//! The JavaScript-facing controller is [`WebGame`]. Import the generated
//! wasm-bindgen module, await its initializer, then construct the controller:
//!
//! ```js
//! import init, { WebGame } from "./pkg/gotg_web.js";
//! await init();
//! const game = new WebGame();
//! game.start("white");
//! console.log(JSON.parse(game.state_json()));
//! ```
//!
//! For network mode, the host JavaScript application owns HTTP/WebSocket I/O:
//! call `start_network`, send non-empty strings from `take_outgoing`, and
//! deliver server events with `receive_server`. The server remains authoritative.

use gotg_client::local_play::{
    self, AutoplaySession, CandidateBudget, DemoSetup, IntelligenceLevel, LocalMatchError,
    PracticeMatch, SmartDeploymentError, AUTOPLAY_STEP_LIMIT,
};
use gotg_client::{
    is_legal_move_destination, ClientSession, ClientStatus, DeploymentDraft, DeploymentDraftError,
    HotSeatSetup, SavedFormation,
};
use gotg_core::GameAction;
use gotg_protocol::{
    ChallengeResult, ClientCommand, CreateRoomRequest, MaskedPiece, Player, Position,
    PublicGameHistory, ViewGameState, PROTOCOL_VERSION, PUBLIC_GAME_HISTORY_VERSION, ROSTER,
};
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Screen {
    Setup,
    Deploy(Player),
    Handoff(Player, bool),
    Playing,
    Demo,
    Finished,
    Waiting,
}

#[wasm_bindgen]
/// JavaScript-facing controller for local and server-hosted games.
///
/// This type does not open a network connection. In network mode, the host
/// JavaScript code exchanges protocol JSON with gotg-server.
pub struct WebGame {
    screen: Screen,
    setup: HotSeatSetup,
    session: Option<ClientSession>,
    notice: String,
    network_mode: bool,
    resyncing: bool,
    outgoing: Option<String>,
    last_deployment_player: Option<Player>,
    practice_settings: Option<PracticeSettings>,
    practice: Option<PracticeMatch>,
    deployment_draft: Option<DeploymentDraft>,
    smart_level: IntelligenceLevel,
    smart_budget: CandidateBudget,
    autoplay: Option<AutoplaySession>,
    demo_setup: Option<DemoSetup>,
    autoplay_levels: Option<[IntelligenceLevel; 2]>,
    autoplay_budget: Option<CandidateBudget>,
    autoplay_step_limit_reached: bool,
    smart_ordinal: u64,
}

#[derive(Clone, Copy)]
struct PracticeSettings {
    human: Player,
    level: IntelligenceLevel,
    budget: CandidateBudget,
}

#[wasm_bindgen]
impl WebGame {
    #[wasm_bindgen(constructor)]
    /// Creates a controller at the first-player selection screen.
    pub fn new() -> Self {
        Self {
            screen: Screen::Setup,
            setup: HotSeatSetup::default(),
            session: None,
            notice: "Choose a first player to begin.".into(),
            network_mode: false,
            resyncing: false,
            outgoing: None,
            last_deployment_player: None,
            practice_settings: None,
            practice: None,
            deployment_draft: None,
            smart_level: IntelligenceLevel::Practice,
            smart_budget: CandidateBudget::default(),
            autoplay: None,
            demo_setup: None,
            autoplay_levels: None,
            autoplay_budget: None,
            autoplay_step_limit_reached: false,
            smart_ordinal: 0,
        }
    }

    /// Creates the versioned JSON body for `POST /rooms`.
    ///
    /// The browser host owns HTTP transport but should use this helper to keep
    /// room creation aligned with the protocol version supported by this Wasm
    /// package.
    pub fn create_room_request_json(&self, first_player: &str) -> Result<String, JsValue> {
        let request = CreateRoomRequest {
            version: PROTOCOL_VERSION,
            first_player: if first_player.eq_ignore_ascii_case("black") {
                Player::Black
            } else {
                Player::White
            },
        };
        serde_json::to_string(&request).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Starts local hot-seat setup. The string `black` selects Black; other
    /// values select White. White deploys first.
    pub fn start(&mut self, first_player: &str) {
        self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
        self.session = None;
        self.network_mode = false;
        self.outgoing = None;
        self.last_deployment_player = None;
        self.practice_settings = None;
        self.practice = None;
        self.deployment_draft = Some(DeploymentDraft::new(Player::White));
        self.smart_level = IntelligenceLevel::Practice;
        self.smart_budget = CandidateBudget::default();
        self.reset_autoplay();
        self.smart_ordinal = 0;
        self.setup.first_player = if first_player.eq_ignore_ascii_case("black") {
            Player::Black
        } else {
            Player::White
        };
        self.screen = Screen::Deploy(Player::White);
        self.notice = "Deploy White's army in rows 0–2.".into();
    }

    /// Starts a browser-local human-versus-intelligence setup.
    ///
    /// `human_side` and `first_player` accept `white` or `black`. `level` is
    /// `practice`, `standard`, or `strong`; budget must be in the supported range.
    pub fn start_practice(
        &mut self,
        human_side: &str,
        first_player: &str,
        level: &str,
        budget: usize,
    ) {
        let Some(level) = parse_level(level) else {
            self.notice = "Choose Practice, Standard, or Strong intelligence.".into();
            return;
        };
        let Some(budget) = CandidateBudget::new(budget) else {
            self.notice = "Choose a valid finite intelligence budget.".into();
            return;
        };
        let human = parse_player(human_side);
        self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
        self.setup.first_player = parse_player(first_player);
        self.session = None;
        self.network_mode = false;
        self.outgoing = None;
        self.last_deployment_player = None;
        self.practice = None;
        self.deployment_draft = Some(DeploymentDraft::new(human));
        self.smart_level = level;
        self.smart_budget = budget;
        self.reset_autoplay();
        self.smart_ordinal = 0;
        self.practice_settings = Some(PracticeSettings {
            human,
            level,
            budget,
        });
        self.screen = Screen::Deploy(human);
        self.notice = format!("Deploy {human:?}'s army to play against {level:?} intelligence.");
    }

    /// Starts a network session for the assigned player, ready to deploy.
    ///
    /// The host must establish the connection and deliver server events via
    /// `receive_server`. The string `black` selects Black; other values select White.
    pub fn start_network(&mut self, player: &str) {
        let player = if player.eq_ignore_ascii_case("black") {
            Player::Black
        } else {
            Player::White
        };
        self.network_mode = true;
        self.resyncing = false;
        self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
        self.last_deployment_player = None;
        self.practice_settings = None;
        self.practice = None;
        self.deployment_draft = Some(DeploymentDraft::new(player));
        self.smart_level = IntelligenceLevel::Practice;
        self.smart_budget = CandidateBudget::default();
        self.reset_autoplay();
        self.smart_ordinal = 0;
        self.session = Some(ClientSession::network(player));
        self.screen = Screen::Deploy(player);
        self.notice = format!("Connected as {player:?}. Deploy privately.");
    }

    /// Call after a reconnect, before applying the server's first event.
    pub fn connection_resumed(&mut self) {
        self.resyncing = true;
    }

    /// Starts a reproducible local two-agent demo.
    ///
    /// The White and Black policies have separate selectable levels. The
    /// returned controller state exposes ranks only in `demo_display` while
    /// this explicitly local demo is active.
    pub fn start_autoplay(
        &mut self,
        first_player: &str,
        white_level: &str,
        black_level: &str,
        budget: usize,
    ) {
        let (Some(white_level), Some(black_level), Some(budget)) = (
            parse_level(white_level),
            parse_level(black_level),
            CandidateBudget::new(budget),
        ) else {
            self.notice = "Choose valid intelligence levels and a finite decision budget.".into();
            return;
        };
        let demo_setup = DemoSetup::new(
            parse_player(first_player),
            [0xD3A0, 0xD3A1],
            [white_level, black_level],
            budget,
        );
        match demo_setup.session() {
            Ok(autoplay) => {
                self.setup.deployments = [Vec::with_capacity(21), Vec::with_capacity(21)];
                self.session = None;
                self.network_mode = false;
                self.outgoing = None;
                self.last_deployment_player = None;
                self.practice_settings = None;
                self.practice = None;
                self.deployment_draft = None;
                self.smart_ordinal = 0;
                self.autoplay = Some(autoplay);
                self.demo_setup = Some(demo_setup);
                self.autoplay_levels = Some([white_level, black_level]);
                self.autoplay_budget = Some(budget);
                self.autoplay_step_limit_reached = false;
                self.screen = Screen::Demo;
                self.notice = "Choose both formations, then start the demo.".into();
            }
            Err(LocalMatchError::Deployment { player, error }) => {
                self.notice = format!("Could not generate {player:?}'s demo formation: {error}")
            }
            Err(error) => self.notice = format!("Could not start two-agent demo: {error}"),
        }
    }

    /// Advances one accepted agent turn, stopping at the presentation cap.
    pub fn autoplay_step(&mut self) {
        if self.demo_setup.is_some() {
            self.notice = "Start the demo before playing.".into();
            return;
        }
        if self.screen != Screen::Demo {
            self.notice = "The two-agent demo is not active.".into();
            return;
        }
        let Some(autoplay) = self.autoplay.as_mut() else {
            self.notice = "The two-agent demo is not active.".into();
            return;
        };
        match autoplay.step() {
            None => {
                self.autoplay_step_limit_reached = true;
                self.notice = format!(
                    "Demo paused at {AUTOPLAY_STEP_LIMIT} steps. This presentation limit is not a game result."
                );
            }
            Some(Ok(step)) => {
                if matches!(step.frame.state, ViewGameState::Finished(_)) {
                    self.notice = "Demo finished.".into();
                } else {
                    self.notice = format!("Demo step {} complete.", autoplay.steps());
                }
            }
            Some(Err(error)) => self.notice = format!("Demo stopped: {error}"),
        }
    }

    /// Shows the next deployment candidate for `side` before the demo starts.
    pub fn demo_next_candidate(&mut self, side: &str) {
        self.change_demo_candidate(side, DemoSetup::next_candidate);
    }

    /// Shows the previous deployment candidate for `side` before the demo starts.
    pub fn demo_previous_candidate(&mut self, side: &str) {
        self.change_demo_candidate(side, DemoSetup::previous_candidate);
    }

    /// Locks in both formations so the agents can play.
    pub fn start_demo(&mut self) {
        if self.demo_setup.take().is_some() {
            self.notice = "Demo started.".into();
        }
    }

    /// Stops the local demo and returns to setup.
    pub fn stop_autoplay(&mut self) {
        self.reset_autoplay();
        self.screen = Screen::Setup;
        self.notice = "Two-agent demo stopped.".into();
    }

    /// Processes one serialized server event in network mode.
    /// Invalid input is reported through the controller notice and does not panic.
    pub fn receive_server(&mut self, message_json: &str) {
        let message = match serde_json::from_str(message_json) {
            Ok(message) => message,
            Err(error) => {
                self.notice = format!("Invalid server event: {error}");
                return;
            }
        };
        let Some(session) = self.session.as_mut() else {
            self.notice = "No network session is active.".into();
            return;
        };
        if let Err(error) = session.receive(message) {
            self.notice = error.to_string();
            return;
        }
        if std::mem::take(&mut self.resyncing) {
            self.notice = "Reconnected.".into();
            // A deployment sent as the socket dropped never arrived: offer the
            // kept draft again instead of waiting forever.
            if let (ClientStatus::DeploymentRequired, Screen::Waiting, Some(draft)) = (
                session.status(),
                &self.screen,
                self.deployment_draft.as_ref(),
            ) {
                self.screen = Screen::Deploy(draft.player());
                self.notice = "Reconnected. Submit your deployment again.".into();
            }
        }
        match session.status() {
            ClientStatus::InProgress => self.screen = Screen::Playing,
            ClientStatus::Finished => self.screen = Screen::Finished,
            ClientStatus::SetupAccepted | ClientStatus::WaitingForOpponent => {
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
    }

    /// Takes the next serialized client message, or an empty string if none exists.
    /// The host should send any non-empty value to the room WebSocket.
    pub fn take_outgoing(&mut self) -> String {
        self.outgoing.take().unwrap_or_default()
    }

    /// Replaces the user-visible status notice.
    pub fn set_notice(&mut self, notice: &str) {
        self.notice = notice.to_owned();
    }

    fn sync_deployment_draft(&mut self, player: Player) {
        if let Some(draft) = &self.deployment_draft {
            self.setup.deployments[player_index(player)] = draft.pieces().to_vec();
            self.last_deployment_player = draft.is_complete().then_some(player);
        }
    }

    /// Places the next roster piece at the given coordinate during setup.
    /// Invalid placements leave setup unchanged and update the notice.
    pub fn deploy(&mut self, row: u8, col: u8) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment is not active.".into();
            return;
        };
        let Some(position) = Position::new(row, col) else {
            self.notice = "Choose a board square.".into();
            return;
        };
        let result = self
            .deployment_draft
            .as_mut()
            .map(|draft| draft.place_next(position));
        match result {
            Some(Ok(piece)) => {
                self.sync_deployment_draft(player);
                let placed = self.setup.deployments[player_index(player)].len();
                self.notice = format!("Placed {placed} of 21: {piece:?}.");
            }
            Some(Err(DeploymentDraftError::OutsideHome)) => {
                self.notice = format!("{player:?} can deploy only in their three home rows.");
            }
            Some(Err(DeploymentDraftError::Occupied)) => {
                self.notice = "That square is occupied. Choose an empty home square.".into();
            }
            Some(Err(error)) => self.notice = error.to_string(),
            None => self.notice = "No deployment draft is active.".into(),
        }
    }

    /// Randomly fills unplaced pieces and rerolls automation-generated pieces.
    pub fn random_deploy(&mut self) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment is not active.".into();
            return;
        };
        let Some(draft) = self.deployment_draft.as_mut() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        if !draft.can_automate() {
            self.notice = "There are no unplaced or automation-generated pieces to deploy.".into();
            return;
        }
        draft.fill_randomly();
        self.sync_deployment_draft(player);
        self.smart_ordinal = 0;
        self.notice = "Random deployment applied to the editable draft.".into();
    }

    /// Updates Smart policy settings and immediately applies a candidate when
    /// the current draft has pieces that automation can place or reroll.
    pub fn set_deployment_intelligence(&mut self, level: &str, budget: usize) {
        let Some(level) = parse_level(level) else {
            self.notice = "Choose Practice, Standard, or Strong intelligence.".into();
            return;
        };
        let Some(budget) = CandidateBudget::new(budget) else {
            self.notice = "Choose a valid finite intelligence budget.".into();
            return;
        };
        self.smart_level = level;
        self.smart_budget = budget;
        if let Some(settings) = self.practice_settings.as_mut() {
            settings.level = level;
            settings.budget = budget;
        }
        if let Screen::Deploy(player) = self.screen {
            self.smart_ordinal = 0;
            self.apply_smart_deployment(player);
        } else {
            self.notice = "Smart deployment settings updated.".into();
        }
    }

    /// Applies the next deterministic Smart candidate to the editable draft.
    pub fn next_smart_deployment(&mut self) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Smart deployment is available during setup.".into();
            return;
        };
        self.smart_ordinal = self.smart_ordinal.wrapping_add(1);
        self.apply_smart_deployment(player);
    }

    /// Applies the previous deterministic Smart candidate when one exists.
    pub fn previous_smart_deployment(&mut self) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Smart deployment is available during setup.".into();
            return;
        };
        if self.smart_ordinal == 0 {
            self.notice = "There is no previous Smart deployment.".into();
            return;
        }
        self.smart_ordinal -= 1;
        self.apply_smart_deployment(player);
    }

    fn apply_smart_deployment(&mut self, player: Player) {
        let Some(draft) = self.deployment_draft.as_ref() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        if !draft.can_automate() {
            self.notice = "There are no unplaced or automation-generated pieces to deploy.".into();
            return;
        }
        let Some(draft) = self.deployment_draft.as_mut() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        match local_play::apply_smart_completion(
            draft,
            self.smart_level,
            self.smart_budget,
            self.smart_ordinal,
        ) {
            Ok(_) => {
                self.sync_deployment_draft(player);
                self.notice = format!(
                    "Smart deployment {} applied to the editable draft.",
                    self.smart_ordinal + 1
                );
            }
            Err(SmartDeploymentError::Generate(error)) => {
                self.notice = format!("Could not generate Smart deployment: {error}")
            }
            Err(SmartDeploymentError::Apply(error)) => {
                self.notice = format!("Could not apply Smart deployment: {error}")
            }
        }
    }

    /// Returns a placed piece to the unplaced roster after the UI confirms removal.
    pub fn remove_deployment_piece(&mut self, row: u8, col: u8) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment editing is not active.".into();
            return;
        };
        let Some(position) = Position::new(row, col) else {
            self.notice = "Choose a valid board square.".into();
            return;
        };
        let result = self
            .deployment_draft
            .as_mut()
            .map(|draft| draft.remove_piece(position));
        match result {
            Some(Ok(removed)) => {
                self.sync_deployment_draft(player);
                self.smart_ordinal = 0;
                self.notice = format!("Returned {:?} to the unplaced roster.", removed.piece);
            }
            Some(Err(error)) => self.notice = error.to_string(),
            None => self.notice = "No deployment draft is active.".into(),
        }
    }

    /// Discards the entire active deployment draft.
    pub fn discard_deployment(&mut self) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment is not active.".into();
            return;
        };
        self.deployment_draft = Some(DeploymentDraft::new(player));
        self.setup.deployments[player_index(player)].clear();
        self.last_deployment_player = None;
        self.smart_ordinal = 0;
        self.notice = "Deployment draft discarded.".into();
    }

    /// Moves a placed piece to another empty square in the active player's home zone.
    pub fn move_deployment_piece(&mut self, from_row: u8, from_col: u8, to_row: u8, to_col: u8) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment editing is not active.".into();
            return;
        };
        let (Some(from), Some(to)) = (
            Position::new(from_row, from_col),
            Position::new(to_row, to_col),
        ) else {
            self.notice = "Choose valid board squares.".into();
            return;
        };
        let result = self
            .deployment_draft
            .as_mut()
            .map(|draft| draft.move_piece(from, to));
        match result {
            Some(Ok(())) => {
                self.sync_deployment_draft(player);
                self.notice = "Formation updated. Save it or continue.".into();
            }
            Some(Err(error)) => self.notice = error.to_string(),
            None => self.notice = "No deployment draft is active.".into(),
        }
    }

    /// Loads and validates a saved formation for the active deployment.
    ///
    /// Invalid or incompatible data leaves the current deployment unchanged.
    pub fn load_formation_json(&mut self, formation_json: &str) -> Result<(), JsValue> {
        self.load_formation_json_inner(formation_json)
            .map_err(|error| JsValue::from_str(&error))
    }

    fn load_formation_json_inner(&mut self, formation_json: &str) -> Result<(), String> {
        const MAX_FORMATION_JSON_BYTES: usize = 16 * 1024;
        if formation_json.len() > MAX_FORMATION_JSON_BYTES {
            return Err("Saved formation file is too large.".into());
        }
        let Screen::Deploy(player) = self.screen else {
            return Err("Deployment is not active.".into());
        };
        let formation: SavedFormation = serde_json::from_str(formation_json)
            .map_err(|error| format!("Invalid saved formation: {error}"))?;
        formation
            .validate_for(player)
            .map_err(|error| error.to_string())?;
        self.deployment_draft = Some(
            DeploymentDraft::from_placements(player, formation.pieces().to_vec())
                .map_err(|error| error.to_string())?,
        );
        self.sync_deployment_draft(player);
        self.smart_ordinal = 0;
        self.notice = format!(
            "Loaded {:?}. You can adjust its layout, save it, or continue.",
            formation.name()
        );
        Ok(())
    }

    /// Encodes the last complete deployment as a validated, versioned JSON formation.
    pub fn save_formation_json(&self, name: &str) -> Result<String, JsValue> {
        let player = self
            .last_deployment_player
            .ok_or_else(|| JsValue::from_str("Complete a deployment before saving it."))?;
        let formation = SavedFormation::new(
            name,
            self.setup.deployments[player_index(player)].clone(),
            player,
        )
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&formation)
            .map_err(|error| JsValue::from_str(&format!("Could not encode formation: {error}")))
    }

    /// Continues after a complete deployment has been reviewed or saved.
    pub fn continue_deployment(&mut self) {
        let Screen::Deploy(player) = self.screen else {
            self.notice = "Deployment is not active.".into();
            return;
        };
        let Some(draft) = self.deployment_draft.as_ref() else {
            self.notice = "No deployment draft is active.".into();
            return;
        };
        let completed = match draft.clone().finalize() {
            Ok(deployment) => deployment,
            Err(error) => {
                self.notice =
                    format!("Complete and validate the deployment before continuing: {error}");
                return;
            }
        };
        self.setup.deployments[player_index(player)] = completed;
        self.submit_deployment(player);
    }

    /// Confirms the current handoff or advances local setup to its next stage.
    pub fn ready(&mut self) {
        match self.screen {
            Screen::Handoff(Player::Black, true) => {
                self.last_deployment_player = None;
                self.deployment_draft = Some(DeploymentDraft::new(Player::Black));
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

    /// Submits a move between board coordinates.
    /// Local play applies it through the shared engine; network play queues a message.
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

    /// Returns UI guidance on whether a visible piece can move to a square.
    /// The core or server still validates every submitted move.
    pub fn can_move_to(&self, from_row: u8, from_col: u8, to_row: u8, to_col: u8) -> bool {
        let (Some(from), Some(to)) = (
            Position::new(from_row, from_col),
            Position::new(to_row, to_col),
        ) else {
            return false;
        };
        if let Some(practice) = &self.practice {
            return is_legal_move_destination(&practice.human_view(), from, to);
        }
        self.session
            .as_ref()
            .and_then(ClientSession::view)
            .is_some_and(|view| is_legal_move_destination(view, from, to))
    }

    /// Offers a draw in the current session.
    pub fn offer_draw(&mut self) {
        self.command(ClientCommand::OfferDraw);
    }
    /// Accepts or rejects the opponent's pending draw offer.
    pub fn respond_draw(&mut self, accept: bool) {
        self.command(ClientCommand::RespondDraw { accept });
    }

    /// Resigns the active local or network session.
    ///
    /// The browser UI asks for confirmation before calling this method.
    pub fn resign(&mut self) {
        self.command(ClientCommand::Resign);
    }

    /// Returns the controller state as JSON for the JavaScript UI.
    /// Includes progress and the redacted player view, never hidden opponent ranks.
    pub fn state_json(&self) -> String {
        let (phase, player, setup_handoff) = match self.screen {
            Screen::Setup => ("setup", "", false),
            Screen::Deploy(player) => ("deploy", player_name(player), false),
            Screen::Handoff(player, setup) => ("handoff", player_name(player), setup),
            Screen::Playing => ("playing", "", false),
            Screen::Demo => ("demo", "", false),
            Screen::Finished => ("finished", "", false),
            Screen::Waiting => ("waiting", "", false),
        };
        let active_draft = match self.screen {
            Screen::Deploy(_) => self.deployment_draft.as_ref(),
            _ => None,
        };
        let placed = active_draft.map_or(0, |draft| draft.pieces().len());
        let unplaced = ROSTER.len().saturating_sub(placed);
        let next_piece = active_draft.and_then(DeploymentDraft::next_piece);
        let deployment = active_draft
            .and_then(|draft| serde_json::to_string(draft.pieces()).ok())
            .unwrap_or_else(|| "[]".into());
        let can_automate = active_draft.is_some_and(DeploymentDraft::can_automate);
        let view = self
            .practice
            .as_ref()
            .map(PracticeMatch::human_view)
            .or_else(|| self.session.as_ref().and_then(ClientSession::view).cloned())
            .and_then(|view| serde_json::to_string(&view).ok())
            .unwrap_or_else(|| "null".into());
        let practice = self.practice_settings.is_some();
        let level = match self.smart_level {
            IntelligenceLevel::Practice => "practice",
            IntelligenceLevel::Standard => "standard",
            IntelligenceLevel::Strong => "strong",
        };
        let budget = self.smart_budget.limit();
        let demo_display = self.demo_display_json();
        let levels = self.autoplay_levels.map(|levels| {
            format!(
                "[{},{}]",
                json_string(level_name(levels[0])),
                json_string(level_name(levels[1]))
            )
        });
        let autoplay_budget = self.autoplay_budget.map(|budget| budget.limit());
        let demo_finished = self.autoplay.as_ref().is_some_and(|autoplay| {
            matches!(
                autoplay.demo_display_frame().state,
                ViewGameState::Finished(_)
            )
        });
        format!(
            "{{\"phase\":{},\"player\":{},\"setup_handoff\":{},\"placed\":{},\"unplaced\":{},\"can_automate\":{},\"next_piece\":{},\"deployment\":{},\"notice\":{},\"view\":{},\"network\":{},\"practice\":{},\"intelligence_level\":{},\"intelligence_budget\":{},\"deployment_preview\":false,\"candidate_ordinal\":{},\"demo_display\":{},\"autoplay_levels\":{},\"autoplay_budget\":{},\"autoplay_steps\":{},\"autoplay_step_limit\":{},\"autoplay_step_limit_reached\":{},\"demo_finished\":{},\"demo_candidates\":{},\"candidate_strategy\":{},\"demo_strategies\":{}}}",
            json_string(phase), json_string(player), setup_handoff, placed,
            unplaced, can_automate,
            next_piece.map(|piece| json_string(&format!("{piece:?}"))).unwrap_or_else(|| "null".into()),
            deployment, json_string(&self.notice), view, self.network_mode, practice,
            json_string(level), budget,
            self.smart_ordinal,
            demo_display,
            levels.unwrap_or_else(|| "null".into()),
            autoplay_budget.map(|value| value.to_string()).unwrap_or_else(|| "null".into()),
            self.autoplay.as_ref().map_or(0, AutoplaySession::steps),
            AUTOPLAY_STEP_LIMIT,
            self.autoplay_step_limit_reached,
            demo_finished,
            self.demo_setup.map_or_else(
                || "null".into(),
                |setup| format!(
                    "[{},{}]",
                    setup.ordinal(Player::White),
                    setup.ordinal(Player::Black)
                )
            ),
            json_string(local_play::smart_strategy(self.smart_level, self.smart_ordinal).name()),
            self.demo_setup.map_or_else(
                || "null".into(),
                |setup| format!(
                    "[{},{}]",
                    json_string(setup.strategy(Player::White).name()),
                    json_string(setup.strategy(Player::Black).name())
                )
            )
        )
    }

    /// Returns the received redacted match history as JSON, if the network
    /// match completed and the server supplied its player-specific history.
    /// The browser host may persist this value locally.
    pub fn completed_history_json(&self) -> Option<String> {
        self.session
            .as_ref()
            .and_then(ClientSession::completed_history)
            .and_then(|history| serde_json::to_string(history).ok())
    }

    /// Validates untrusted locally stored public history and returns its
    /// canonical JSON representation for the browser replay screen.
    pub fn validate_completed_history_json(&self, history_json: &str) -> Result<String, JsValue> {
        const MAX_HISTORY_JSON_BYTES: usize = 4 * 1024 * 1024;
        if history_json.len() > MAX_HISTORY_JSON_BYTES {
            return Err(JsValue::from_str("Saved match history is too large."));
        }
        let history: PublicGameHistory = serde_json::from_str(history_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid saved match history: {error}")))?;
        validate_public_history(&history).map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&history)
            .map_err(|error| JsValue::from_str(&format!("Could not encode match history: {error}")))
    }
}

fn validate_public_history(history: &PublicGameHistory) -> Result<(), String> {
    use std::collections::BTreeSet;

    if history.version != PUBLIC_GAME_HISTORY_VERSION {
        return Err(format!(
            "unsupported public history version {}",
            history.version
        ));
    }
    if history.initial_view.viewer != history.viewer || history.final_view.viewer != history.viewer
    {
        return Err("saved history contains a view for another player".into());
    }
    if !matches!(history.final_view.state, ViewGameState::Finished(_)) {
        return Err("saved history does not end in a finished match".into());
    }
    if !matches!(history.initial_view.state, ViewGameState::InProgress { .. })
        || history.events.is_empty()
        || history
            .events
            .last()
            .is_none_or(|event| event.game_over.is_none())
    {
        return Err("saved history has no valid terminal action".into());
    }
    if history.events.iter().any(|event| {
        event.view.viewer != history.viewer
            || event.game_over.is_some() != matches!(event.view.state, ViewGameState::Finished(_))
    }) {
        return Err("saved history contains an inconsistent event view".into());
    }
    if history.events[..history.events.len().saturating_sub(1)]
        .iter()
        .any(|event| event.game_over.is_some())
    {
        return Err("saved history contains events after the match ended".into());
    }
    let expected_final = history
        .events
        .last()
        .map(|event| &event.view)
        .unwrap_or(&history.initial_view);
    if expected_final != &history.final_view {
        return Err("saved history final view does not match its last event".into());
    }

    for view in std::iter::once(&history.initial_view)
        .chain(history.events.iter().map(|event| &event.view))
        .chain(std::iter::once(&history.final_view))
    {
        let mut ids = BTreeSet::new();
        let mut positions = BTreeSet::new();
        for piece in &view.pieces {
            if !ids.insert(piece.id) || !positions.insert(piece.position) {
                return Err("saved history contains duplicate piece IDs or squares".into());
            }
            match (piece.owner == history.viewer, &piece.piece) {
                (true, MaskedPiece::Visible { .. }) | (false, MaskedPiece::Hidden { .. }) => {}
                _ => return Err("saved history violates player-rank privacy".into()),
            }
        }
    }
    Ok(())
}

impl WebGame {
    fn change_demo_candidate(&mut self, side: &str, change: fn(&mut DemoSetup, Player)) {
        let Some(mut demo_setup) = self.demo_setup else {
            self.notice = "Formations can only change before the demo starts.".into();
            return;
        };
        change(&mut demo_setup, parse_player(side));
        match demo_setup.session() {
            Ok(autoplay) => {
                self.autoplay = Some(autoplay);
                self.demo_setup = Some(demo_setup);
            }
            Err(error) => self.notice = format!("Could not change the formation: {error}"),
        }
    }

    fn reset_autoplay(&mut self) {
        self.autoplay = None;
        self.demo_setup = None;
        self.autoplay_levels = None;
        self.autoplay_budget = None;
        self.autoplay_step_limit_reached = false;
    }

    fn demo_display_json(&self) -> String {
        if self.screen != Screen::Demo {
            return "null".into();
        }
        let Some(autoplay) = &self.autoplay else {
            return "null".into();
        };
        let frame = autoplay.demo_display_frame();
        let pieces: Vec<_> = frame
            .pieces
            .iter()
            .map(|piece| {
                serde_json::json!({
                    "id": piece.id,
                    "owner": piece.owner,
                    "rank": piece.rank,
                    "position": piece.position,
                })
            })
            .collect();
        serde_json::json!({
            "version": frame.version,
            "state": frame.state,
            "pieces": pieces,
            "last_transition": frame.last_transition,
        })
        .to_string()
    }

    fn submit_deployment(&mut self, player: Player) {
        self.last_deployment_player = Some(player);
        // A network deployment can be lost in transit, so its draft is kept.
        if !self.network_mode {
            self.deployment_draft = None;
        }
        if self.network_mode {
            let message = gotg_protocol::ClientMessage {
                version: gotg_protocol::PROTOCOL_VERSION,
                command: ClientCommand::Deploy {
                    pieces: self.setup.deployments[player_index(player)].clone(),
                },
            };
            match serde_json::to_string(&message) {
                Ok(text) => {
                    self.outgoing = Some(text);
                    self.screen = Screen::Waiting;
                    self.notice =
                        format!("Deployment sent for {player:?}; waiting for the other player.");
                }
                Err(error) => self.notice = format!("Could not encode deployment: {error}"),
            }
        } else if let Some(settings) = self.practice_settings {
            match local_play::start_practice(
                settings.human,
                &self.setup.deployments[player_index(settings.human)],
                self.setup.first_player,
                settings.level,
                settings.budget,
            ) {
                Ok(practice) => {
                    self.practice = Some(practice);
                    self.screen = Screen::Playing;
                    self.notice = "Local practice match started.".into();
                    self.advance_practice_agent();
                }
                Err(LocalMatchError::Deployment { error, .. }) => {
                    self.notice = format!("Could not generate intelligence deployment: {error}")
                }
                Err(error) => {
                    self.notice = format!("Could not start local practice match: {error}");
                }
            }
        } else {
            self.screen = Screen::Handoff(player.opponent(), true);
            self.notice = format!(
                "{player:?} deployment is hidden. Pass the device to {:?}.",
                player.opponent()
            );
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
        if self.screen != Screen::Playing {
            self.notice = "The game is not ready for that action.".into();
            return;
        }
        if let Some(practice) = self.practice.as_mut() {
            let player = practice.human_view().viewer;
            let action = match command {
                ClientCommand::Move { from, to } => GameAction::Move { player, from, to },
                ClientCommand::Resign => GameAction::Resign { player },
                _ => {
                    self.notice =
                        "Draw offers are unavailable in local intelligence practice.".into();
                    return;
                }
            };
            match practice.human_action(action) {
                Ok(transition) => {
                    self.notice = match transition.challenge {
                        Some(ChallengeResult::AttackerWins) => "Challenge: attacker wins.".into(),
                        Some(ChallengeResult::DefenderWins) => "Challenge: defender wins.".into(),
                        Some(ChallengeResult::BothEliminated) => {
                            "Challenge: both pieces are eliminated.".into()
                        }
                        None => "Action accepted.".into(),
                    };
                    self.advance_practice_agent();
                }
                Err(error) => self.notice = error.to_string(),
            }
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        match session.dispatch(command) {
            Ok(outcome) => {
                if let Some(message) = outcome.outgoing {
                    match serde_json::to_string(&message) {
                        Ok(text) => {
                            self.outgoing = Some(text);
                            self.notice = "Command sent; awaiting server.".into();
                        }
                        Err(error) => self.notice = format!("Could not encode command: {error}"),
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

    fn advance_practice_agent(&mut self) {
        loop {
            let Some(practice) = self.practice.as_mut() else {
                return;
            };
            let view = practice.human_view();
            match view.state {
                ViewGameState::Finished(_) => {
                    self.screen = Screen::Finished;
                    return;
                }
                ViewGameState::InProgress { turn, .. } if turn != view.viewer => {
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
                                    "Intelligence challenge: both pieces are eliminated.".into()
                                }
                                None => "Intelligence moved.".into(),
                            };
                        }
                        Ok(None) => return,
                        Err(error) => {
                            self.notice = format!("Intelligence stopped: {error}");
                            return;
                        }
                    }
                }
                _ => return,
            }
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
fn parse_player(value: &str) -> Player {
    if value.eq_ignore_ascii_case("black") {
        Player::Black
    } else {
        Player::White
    }
}
fn parse_level(value: &str) -> Option<IntelligenceLevel> {
    if value.eq_ignore_ascii_case("practice") {
        Some(IntelligenceLevel::Practice)
    } else if value.eq_ignore_ascii_case("standard") {
        Some(IntelligenceLevel::Standard)
    } else if value.eq_ignore_ascii_case("strong") {
        Some(IntelligenceLevel::Strong)
    } else {
        None
    }
}

fn level_name(level: IntelligenceLevel) -> &'static str {
    match level {
        IntelligenceLevel::Practice => "practice",
        IntelligenceLevel::Standard => "standard",
        IntelligenceLevel::Strong => "strong",
    }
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
    use gotg_core::{GameAction, GameRecorder, PlacedPiece};
    use gotg_protocol::DeploymentPiece;
    use gotg_protocol::MaskedPiece;

    fn completed_history(viewer: Player) -> gotg_core::PublicGameHistory {
        let placements = [Player::White, Player::Black]
            .into_iter()
            .flat_map(|owner| {
                ROSTER
                    .iter()
                    .enumerate()
                    .map(move |(piece_index, piece)| PlacedPiece {
                        id: gotg_core::PieceId(
                            (piece_index + usize::from(owner == Player::Black) * 21) as u32,
                        ),
                        owner,
                        piece: *piece,
                        position: Position {
                            row: if owner == Player::White {
                                (piece_index / 7) as u8
                            } else {
                                5 + (piece_index / 7) as u8
                            },
                            col: (piece_index % 7) as u8,
                        },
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
    fn room_creation_request_uses_current_protocol_version() {
        let game = WebGame::new();
        let request: CreateRoomRequest = serde_json::from_str(
            &game
                .create_room_request_json("black")
                .expect("serialize room request"),
        )
        .expect("decode room request");

        assert_eq!(request.version, PROTOCOL_VERSION);
        assert_eq!(request.first_player, Player::Black);
    }
    #[test]
    fn deployment_flow_masks_opponent_ranks_in_serialized_state() {
        let mut game = WebGame::new();
        game.start("white");
        for row in 0..3 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();
        game.ready();
        for row in 5..8 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();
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

    #[test]
    fn browser_practice_starts_with_selected_tier_and_keeps_human_view_redacted() {
        let mut game = WebGame::new();
        game.start_practice("white", "black", "strong", 32);
        assert_eq!(game.screen, Screen::Deploy(Player::White));
        assert!(!game.network_mode);

        for row in 0..3 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();

        assert_eq!(game.screen, Screen::Playing);
        let state: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid practice state");
        assert_eq!(state["practice"], true);
        assert_eq!(state["network"], false);
        assert_eq!(state["intelligence_level"], "strong");
        assert_eq!(state["intelligence_budget"], 32);
        assert!(game.take_outgoing().is_empty());
        assert_eq!(state["view"]["viewer"], "White");
        assert!(state["view"]["pieces"]
            .as_array()
            .expect("redacted player view")
            .iter()
            .filter(|piece| piece["owner"] == "Black")
            .all(|piece| piece["piece"]["visibility"] == "hidden"));
        assert!(matches!(
            state["view"]["state"].as_object().and_then(|state| state.get("InProgress")),
            Some(turn) if turn["turn"] == "White"
        ));

        let view = game
            .practice
            .as_ref()
            .expect("practice runner")
            .human_view();
        let action = view.pieces.iter().find_map(|piece| {
            if piece.owner != Player::White || !matches!(piece.piece, MaskedPiece::Visible(_)) {
                return None;
            }
            view.legal_move_destinations(piece.position)
                .first()
                .map(|target| (piece.position, target.position))
        });
        let (from, to) = action.expect("human has a legal move");
        assert!(game.can_move_to(from.row, from.col, to.row, to.col));
        game.move_piece(from.row, from.col, to.row, to.col);
        assert_eq!(game.screen, Screen::Playing);
        let after_move: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid state after agent reply");
        assert!(game.take_outgoing().is_empty());
        assert_eq!(after_move["view"]["viewer"], "White");
        assert!(after_move["view"]["pieces"]
            .as_array()
            .expect("player view remains redacted")
            .iter()
            .filter(|piece| piece["owner"] == "Black")
            .all(|piece| piece["piece"]["visibility"] == "hidden"));
    }

    #[test]
    fn browser_practice_rejects_unknown_levels_and_unbounded_budgets() {
        let mut game = WebGame::new();
        game.start_practice("white", "white", "expert", 32);
        assert_eq!(game.screen, Screen::Setup);
        assert!(game.practice_settings.is_none());

        game.start_practice("white", "white", "practice", 257);
        assert_eq!(game.screen, Screen::Setup);
        assert!(game.practice_settings.is_none());
    }

    #[test]
    fn browser_practice_can_be_played_as_black_against_a_white_first_agent() {
        let mut game = WebGame::new();
        game.start_practice("black", "white", "practice", 1);
        for row in 5..8 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();

        assert_eq!(game.screen, Screen::Playing);
        let state: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid Black practice state");
        assert_eq!(state["view"]["viewer"], "Black");
        assert_eq!(state["intelligence_level"], "practice");
        assert_eq!(state["intelligence_budget"], 1);
        assert!(state["view"]["pieces"]
            .as_array()
            .expect("redacted Black player view")
            .iter()
            .filter(|piece| piece["owner"] == "White")
            .all(|piece| piece["piece"]["visibility"] == "hidden"));
    }

    #[test]
    fn browser_autoplay_is_reproducible_and_uses_a_separate_full_rank_display_payload() {
        let mut first = WebGame::new();
        let mut second = WebGame::new();
        first.start_autoplay("black", "standard", "strong", 32);
        first.start_demo();
        second.start_autoplay("black", "standard", "strong", 32);
        second.start_demo();

        let initial: serde_json::Value =
            serde_json::from_str(&first.state_json()).expect("valid demo state");
        let second_initial: serde_json::Value =
            serde_json::from_str(&second.state_json()).expect("valid second demo state");
        assert_eq!(initial, second_initial);
        assert_eq!(initial["phase"], "demo");
        assert_eq!(initial["network"], false);
        assert_eq!(initial["view"], serde_json::Value::Null);
        assert_eq!(
            initial["autoplay_levels"],
            serde_json::json!(["standard", "strong"])
        );
        assert_eq!(initial["autoplay_budget"], 32);
        assert_eq!(
            initial["demo_display"]["pieces"].as_array().map(Vec::len),
            Some(42)
        );
        assert!(initial["demo_display"]["pieces"]
            .as_array()
            .expect("demo display pieces")
            .iter()
            .any(|piece| piece["owner"] == "White" && piece["rank"] == "Flag"));
        assert!(initial["demo_display"]["pieces"]
            .as_array()
            .expect("demo display pieces")
            .iter()
            .any(|piece| piece["owner"] == "Black" && piece["rank"] == "Flag"));
        assert!(initial["demo_display"]["state"].get("InProgress").is_some());

        first.autoplay_step();
        second.autoplay_step();
        assert_eq!(first.state_json(), second.state_json());
        let after_step: serde_json::Value =
            serde_json::from_str(&first.state_json()).expect("valid stepped demo state");
        assert_eq!(after_step["autoplay_steps"], 1);
        assert!(after_step["demo_display"]["last_transition"].is_object());
        assert!(first.take_outgoing().is_empty());
        assert!(second.take_outgoing().is_empty());

        first.start_network("white");
        let network: serde_json::Value =
            serde_json::from_str(&first.state_json()).expect("valid network state");
        assert_eq!(network["demo_display"], serde_json::Value::Null);
        assert!(first.autoplay.is_none());
    }

    #[test]
    fn browser_autoplay_step_cap_is_not_a_game_result_and_stop_returns_to_setup() {
        let mut game = WebGame::new();
        game.start_autoplay("white", "practice", "practice", 1);
        game.start_demo();
        game.autoplay = game.autoplay.take().map(|demo| demo.with_step_limit(0));
        let before = game.demo_display_json();
        game.autoplay_step();

        let capped: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid capped demo state");
        assert_eq!(capped["autoplay_steps"], 0);
        assert_eq!(capped["autoplay_step_limit_reached"], true);
        assert!(capped["demo_display"]["state"].get("InProgress").is_some());
        assert_eq!(capped["demo_display"]["state"].get("Finished"), None);
        assert_eq!(game.demo_display_json(), before);
        assert!(capped["notice"].as_str().is_some_and(|notice| {
            notice.contains("presentation limit") && notice.contains("not a game result")
        }));

        game.stop_autoplay();
        let stopped: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid setup state after stop");
        assert_eq!(game.screen, Screen::Setup);
        assert_eq!(stopped["demo_display"], serde_json::Value::Null);
        assert!(game.take_outgoing().is_empty());
    }

    #[test]
    fn smart_deployment_applies_directly_and_random_can_replace_it() {
        let mut game = WebGame::new();
        game.start_practice("white", "white", "standard", 32);
        game.deploy(0, 0);
        game.deploy(0, 1);
        let manual = game.setup.deployments[0].clone();

        game.set_deployment_intelligence("standard", 32);
        let first: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid applied Smart deployment state");
        assert_eq!(first["deployment_preview"], false);
        assert_eq!(first["candidate_ordinal"], 0);
        assert_eq!(first["placed"], 21);
        assert_eq!(first["unplaced"], 0);
        assert_eq!(first["can_automate"], true);
        assert_eq!(first["deployment"].as_array().map(Vec::len), Some(21));
        assert_eq!(game.screen, Screen::Deploy(Player::White));
        assert!(game.take_outgoing().is_empty());
        for placement in &manual {
            assert!(first["deployment"].as_array().is_some_and(|pieces| {
                pieces
                    .iter()
                    .any(|piece| piece == &serde_json::json!(placement))
            }));
        }

        game.random_deploy();
        let randomized: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid randomized state");
        assert_eq!(randomized["placed"], 21);
        assert_eq!(randomized["deployment"].as_array().map(Vec::len), Some(21));
        for placement in &manual {
            assert!(randomized["deployment"].as_array().is_some_and(|pieces| {
                pieces
                    .iter()
                    .any(|piece| piece == &serde_json::json!(placement))
            }));
        }

        game.set_deployment_intelligence("strong", 128);
        let smart_again: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid Smart reroll state");
        assert_eq!(smart_again["candidate_ordinal"], 0);
        assert_eq!(smart_again["placed"], 21);
        assert_eq!(smart_again["deployment_preview"], false);
        assert_eq!(game.setup.deployments[0].len(), 21);
        assert!(manual
            .iter()
            .all(|placement| game.setup.deployments[0].contains(placement)));
        assert_eq!(game.screen, Screen::Deploy(Player::White));
        assert!(game.take_outgoing().is_empty());

        game.next_smart_deployment();
        assert_eq!(game.smart_ordinal, 1);
        assert!(manual
            .iter()
            .all(|placement| game.setup.deployments[0].contains(placement)));
        game.previous_smart_deployment();
        assert_eq!(game.smart_ordinal, 0);
        assert!(manual
            .iter()
            .all(|placement| game.setup.deployments[0].contains(placement)));

        game.continue_deployment();
        assert_eq!(game.setup.deployments[0].len(), 21);
        assert_eq!(game.screen, Screen::Playing);
        let state: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid accepted practice state");
        assert!(state["view"]["pieces"]
            .as_array()
            .expect("player view")
            .iter()
            .filter(|piece| piece["owner"] == "Black")
            .all(|piece| piece["piece"]["visibility"] == "hidden"));
    }

    #[test]
    fn smart_deployment_is_available_in_hotseat_and_network_before_finalize() {
        let mut hotseat = WebGame::new();
        hotseat.start("white");
        hotseat.deploy(0, 0);
        hotseat.set_deployment_intelligence("practice", 32);
        assert_eq!(hotseat.screen, Screen::Deploy(Player::White));
        assert_eq!(hotseat.setup.deployments[0].len(), 21);
        assert!(hotseat.take_outgoing().is_empty());
        hotseat.continue_deployment();
        assert_eq!(hotseat.screen, Screen::Handoff(Player::Black, true));

        let mut network = WebGame::new();
        network.start_network("white");
        network.deploy(0, 0);
        network.set_deployment_intelligence("standard", 32);
        assert_eq!(network.screen, Screen::Deploy(Player::White));
        assert_eq!(network.setup.deployments[0].len(), 21);
        assert!(network.take_outgoing().is_empty());
        network.continue_deployment();
        assert_eq!(network.screen, Screen::Waiting);
        let message = gotg_protocol::ClientMessage::decode(&network.take_outgoing())
            .expect("finalized network deployment message");
        assert!(
            matches!(message.command, ClientCommand::Deploy { ref pieces } if pieces.len() == 21)
        );
    }

    #[test]
    fn removing_and_manually_moving_smart_pieces_updates_the_editable_draft() {
        let mut game = WebGame::new();
        game.start("white");
        game.deploy(0, 0);
        game.set_deployment_intelligence("standard", 32);
        let draft = game
            .deployment_draft
            .as_ref()
            .expect("deployment draft after Smart");
        let automated: Vec<_> = draft
            .pieces()
            .iter()
            .filter(|placed| draft.is_automated(placed.position))
            .cloned()
            .collect();
        let removed = automated.first().expect("an automated placement").clone();
        let moved = automated
            .get(1)
            .expect("another automated placement")
            .clone();

        game.remove_deployment_piece(removed.position.row, removed.position.col);
        assert_eq!(game.setup.deployments[0].len(), 20);
        game.move_deployment_piece(
            moved.position.row,
            moved.position.col,
            removed.position.row,
            removed.position.col,
        );
        let manually_moved = DeploymentPiece {
            piece: moved.piece,
            position: removed.position,
        };
        assert!(game.setup.deployments[0].contains(&manually_moved));
        assert!(!game
            .deployment_draft
            .as_ref()
            .expect("active draft")
            .is_automated(removed.position));

        game.random_deploy();
        assert_eq!(game.setup.deployments[0].len(), 21);
        assert!(game.setup.deployments[0].contains(&manually_moved));
        assert!(game.take_outgoing().is_empty());
        game.discard_deployment();
        assert!(game.setup.deployments[0].is_empty());
        let state: serde_json::Value =
            serde_json::from_str(&game.state_json()).expect("valid discarded draft state");
        assert_eq!(state["placed"], 0);
        assert_eq!(state["unplaced"], 21);
    }

    #[test]
    fn network_random_deployment_emits_versioned_private_deployment_command() {
        let mut game = WebGame::new();
        game.start_network("White");
        game.random_deploy();
        assert_eq!(game.screen, Screen::Deploy(Player::White));
        assert!(game.take_outgoing().is_empty());
        game.set_deployment_intelligence("strong", 32);
        assert_eq!(game.screen, Screen::Deploy(Player::White));
        assert!(game.take_outgoing().is_empty());
        game.continue_deployment();
        assert_eq!(game.screen, Screen::Waiting);
        let message: gotg_protocol::ClientMessage =
            serde_json::from_str(&game.take_outgoing()).expect("versioned deployment command");
        match message.command {
            ClientCommand::Deploy { pieces } => assert_eq!(pieces.len(), 21),
            _ => panic!("random deployment must emit a deploy command"),
        }
    }

    #[test]
    fn local_resignation_ends_match_without_revealing_opponent_ranks() {
        let mut game = WebGame::new();
        game.start("white");
        for row in 0..3 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();
        game.ready();
        for row in 5..8 {
            for col in 0..7 {
                game.deploy(row, col);
            }
        }
        game.continue_deployment();
        game.ready();
        game.ready();
        game.resign();

        let payload = serde_json::from_str::<serde_json::Value>(&game.state_json())
            .expect("valid finished state");
        assert_eq!(payload["phase"], "finished");
        assert_eq!(
            payload["view"]["state"]["Finished"]["Resigned"]["player"],
            "White"
        );
        assert!(payload["view"]["pieces"]
            .as_array()
            .expect("player view pieces")
            .iter()
            .filter(|piece| piece["owner"] == "Black")
            .all(|piece| piece["piece"]["visibility"] == "hidden"));
    }

    #[test]
    fn saved_formation_can_be_loaded_adjusted_and_saved_again() {
        let mut game = WebGame::new();
        game.start_network("White");
        game.random_deploy();
        let saved = game
            .save_formation_json("Opening")
            .expect("complete deployment saves");
        let original: SavedFormation = serde_json::from_str(&saved).expect("saved JSON");
        original
            .validate_for(Player::White)
            .expect("saved army is valid");

        let mut reloaded = WebGame::new();
        reloaded.start_network("White");
        reloaded
            .load_formation_json(&saved)
            .expect("load valid formation");
        assert_eq!(reloaded.screen, Screen::Deploy(Player::White));
        assert!(reloaded.take_outgoing().is_empty());

        let from = original.pieces()[0].position;
        let to = Position {
            row: from.row,
            col: (from.col + 1) % 9,
        };
        if original.pieces().iter().any(|piece| piece.position == to) {
            let empty = (0..3)
                .flat_map(|row| (0..9).map(move |col| Position { row, col }))
                .find(|candidate| {
                    original
                        .pieces()
                        .iter()
                        .all(|piece| piece.position != *candidate)
                })
                .expect("home rank has an empty square");
            reloaded.move_deployment_piece(from.row, from.col, empty.row, empty.col);
        } else {
            reloaded.move_deployment_piece(from.row, from.col, to.row, to.col);
        }
        let edited = reloaded
            .save_formation_json("Opening")
            .expect("edited formation saves");
        let edited: SavedFormation = serde_json::from_str(&edited).expect("edited JSON");
        edited
            .validate_for(Player::White)
            .expect("edited army remains valid");
        assert_ne!(edited.pieces(), original.pieces());

        reloaded.continue_deployment();
        assert_eq!(reloaded.screen, Screen::Waiting);
        let message = gotg_protocol::ClientMessage::decode(&reloaded.take_outgoing())
            .expect("deployment command");
        assert_eq!(
            message.command,
            ClientCommand::Deploy {
                pieces: edited.pieces().to_vec()
            }
        );
    }

    #[test]
    fn invalid_saved_formations_do_not_change_the_active_deployment() {
        let mut game = WebGame::new();
        game.start_network("White");
        game.random_deploy();
        let original = game.setup.deployments[0].clone();
        let saved = game
            .save_formation_json("Opening")
            .expect("complete deployment saves");

        let mut unsupported_version: serde_json::Value =
            serde_json::from_str(&saved).expect("saved JSON");
        unsupported_version["format_version"] = serde_json::json!(2);

        let mut incomplete: serde_json::Value = serde_json::from_str(&saved).expect("saved JSON");
        incomplete["pieces"]
            .as_array_mut()
            .expect("pieces array")
            .pop();

        let mut duplicate_square: serde_json::Value =
            serde_json::from_str(&saved).expect("saved JSON");
        let first_position = duplicate_square["pieces"][0]["position"].clone();
        duplicate_square["pieces"][1]["position"] = first_position;

        let mut out_of_zone: serde_json::Value = serde_json::from_str(&saved).expect("saved JSON");
        out_of_zone["pieces"][0]["position"]["row"] = serde_json::json!(4);

        let invalid_formations = [
            ("malformed JSON", "{".to_owned()),
            ("unsupported version", unsupported_version.to_string()),
            ("incomplete roster", incomplete.to_string()),
            ("duplicate square", duplicate_square.to_string()),
            ("out-of-zone piece", out_of_zone.to_string()),
        ];

        for (case, formation_json) in invalid_formations {
            assert!(
                game.load_formation_json_inner(&formation_json).is_err(),
                "{case} should be rejected"
            );
            assert_eq!(
                game.setup.deployments[0], original,
                "{case} should not change the active deployment"
            );
        }
    }

    #[test]
    fn network_resignation_emits_protocol_v3_command() {
        let mut game = WebGame::new();
        game.start_network("black");
        let view = gotg_protocol::PlayerView {
            version: 1,
            viewer: Player::Black,
            state: ViewGameState::InProgress {
                turn: Player::White,
                pending_draw: None,
            },
            pieces: Vec::new(),
        };
        let message = gotg_protocol::ServerMessage::new(gotg_protocol::ServerEvent::View { view });
        game.receive_server(&serde_json::to_string(&message).expect("serialize view"));
        assert_eq!(game.screen, Screen::Playing);

        game.resign();
        let outgoing = gotg_protocol::ClientMessage::decode(&game.take_outgoing())
            .expect("protocol v3 resignation command");
        assert_eq!(outgoing.version, gotg_protocol::PROTOCOL_VERSION);
        assert_eq!(outgoing.command, ClientCommand::Resign);
    }

    #[test]
    fn web_controller_exposes_only_its_received_completed_history() {
        let history = completed_history(Player::White);
        let message =
            gotg_protocol::ServerMessage::new(gotg_protocol::ServerEvent::CompletedHistory {
                history: history.clone(),
            });
        let mut game = WebGame::new();
        game.start_network("White");
        game.receive_server(&serde_json::to_string(&message).expect("serialize history event"));

        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&game.state_json())
                .expect("controller state JSON")["phase"],
            "finished"
        );
        let json = game
            .completed_history_json()
            .expect("received completed history");
        let exposed: gotg_core::PublicGameHistory =
            serde_json::from_str(&json).expect("decode exposed history");
        assert_eq!(exposed, history);
        for piece in exposed.initial_view.pieces {
            if piece.owner == Player::Black {
                assert!(matches!(piece.piece, MaskedPiece::Hidden { .. }));
            }
        }
    }

    #[test]
    fn stored_public_history_validation_rejects_unsupported_and_inconsistent_records() {
        let history = completed_history(Player::White);
        assert_eq!(validate_public_history(&history), Ok(()));

        let mut unsupported = history.clone();
        unsupported.version += 1;
        assert!(validate_public_history(&unsupported).is_err());

        let mut wrong_viewer = history.clone();
        wrong_viewer.events[0].view.viewer = Player::Black;
        assert!(validate_public_history(&wrong_viewer).is_err());

        let mut revealed_opponent = history.clone();
        let opponent = revealed_opponent
            .initial_view
            .pieces
            .iter_mut()
            .find(|piece| piece.owner == Player::Black)
            .expect("opponent piece exists");
        opponent.piece = MaskedPiece::Visible(ROSTER[0]);
        assert!(validate_public_history(&revealed_opponent).is_err());

        let mut mismatched_final = history;
        mismatched_final.final_view.state =
            ViewGameState::Finished(gotg_core::GameOverReason::Draw);
        assert!(validate_public_history(&mismatched_final).is_err());
    }

    #[test]
    fn a_deployment_lost_in_a_dropped_socket_can_be_sent_again() {
        let mut game = WebGame::new();
        game.start_network("White");
        let event =
            |event| serde_json::to_string(&gotg_protocol::ServerMessage::new(event)).unwrap();
        game.receive_server(&event(gotg_protocol::ServerEvent::DeploymentRequired));
        game.random_deploy();
        game.continue_deployment();
        assert!(!game.take_outgoing().is_empty());

        game.connection_resumed();
        game.receive_server(&event(gotg_protocol::ServerEvent::DeploymentRequired));
        assert!(matches!(game.screen, Screen::Deploy(Player::White)));
        game.continue_deployment();
        assert!(!game.take_outgoing().is_empty());
    }
}
