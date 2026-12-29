import { createConnection } from "./connection.mjs";
import init, { WebGame } from "./pkg/gotg_web.js";
import { createMatchLibrary, MATCH_LIBRARY_KEY } from "./match-library.mjs";
import {
  clickDeploymentSquare,
  deploymentControls,
  discardDeployment,
  dragDeploymentPiece,
  deploymentDragTargets,
  updateDeploymentDragHighlights,
  navigateSmartDeployment,
  removeSelectedDeploymentPiece,
  setSmartDeploymentSettings,
} from "./deployment-controls.mjs";

const assets = "./assets/pieces/";
const boardAssets = "./assets/board/";
const pieceFiles = {
  General5Star: "001", General4Star: "002", General3Star: "003", General2Star: "004", General1Star: "005",
  Colonel: "006", LtColonel: "007", Major: "008", Captain: "009", FirstLieutenant: "010",
  SecondLieutenant: "011", Sergeant: "012", Private: "014", Flag: "flag", Spy: "spy",
};
const shortNames = {
  General5Star: "G5", General4Star: "G4", General3Star: "G3", General2Star: "G2", General1Star: "G1",
  Colonel: "COL", LtColonel: "LTC", Major: "MAJ", Captain: "CPT", FirstLieutenant: "1LT",
  SecondLieutenant: "2LT", Sergeant: "SGT", Private: "PVT", Flag: "FLG", Spy: "SPY",
};
const app = document.querySelector("#app");
const notice = document.querySelector("#notice");
const formationsStorageKey = "gotg.saved-formations.v1";
let selected = null;
let selectedDeployment = null;
let activeDrag = null;
let suppressClickAfterDrag = false;
let connection = null;
let hasConnected = false;
const rejoinStorageKey = "gotg.rejoin.v1";
let roomCode = new URLSearchParams(window.location.search).get("room") ?? "";
let showingMatchLibrary = false;
let replayMatchId = null;
let replayStep = 0;
let autoplayTimer = null;

await init();
const game = new WebGame();
const matchLibrary = createMatchLibrary({
  storage: window.localStorage,
  validateHistory: (history) => JSON.parse(game.validate_completed_history_json(JSON.stringify(history))),
});
render();

function state() { return JSON.parse(game.state_json()); }
function readSavedFormations() {
  const raw = window.localStorage.getItem(formationsStorageKey);
  if (raw === null) return [];
  const saved = JSON.parse(raw);
  if (!Array.isArray(saved)) throw new Error("Saved formations storage has an invalid format.");
  return saved;
}
function writeSavedFormations(formations) {
  window.localStorage.setItem(formationsStorageKey, JSON.stringify(formations));
}
function saveCompletedHistory() {
  return matchLibrary.save(game.completed_history_json());
}
function selectedFormationIndex(select) {
  if (!select || select.value === "") return null;
  const index = Number(select.value);
  return Number.isInteger(index) ? index : null;
}
async function connectNetwork(server, firstPlayer, room) {
  try {
    notice.textContent = "Connecting to server…";
    const base = new URL(server);
    const joining = Boolean(room.trim());
    const endpoint = joining ? `/rooms/${encodeURIComponent(room.trim())}/join` : "/rooms";
    const response = await fetch(new URL(endpoint, base), {
      method: "POST",
      headers: { "content-type": "application/json" },
      ...(joining ? {} : { body: game.create_room_request_json(firstPlayer) }),
    });
    if (!response.ok) throw new Error(`Room request failed (${response.status})`);
    const credentials = await response.json();
    roomCode = credentials.room_code;
    const seat = {
      server: base.href,
      room: credentials.room_code,
      player: credentials.player,
      token: credentials.reconnect_token,
    };
    remember(seat);
    openSeat(seat);
  } catch (error) {
    game.set_notice(error.message ?? String(error));
    render();
  }
}
// The seat survives a reload of this tab. Storage can be blocked, so every
// access is optional.
function remember(seat) {
  try { sessionStorage.setItem(rejoinStorageKey, JSON.stringify(seat)); } catch {}
}
function forget() {
  try { sessionStorage.removeItem(rejoinStorageKey); } catch {}
}
function rememberedSeat() {
  try { return JSON.parse(sessionStorage.getItem(rejoinStorageKey)); } catch { return null; }
}
function openSeat({ server, room, player, token }) {
  const base = new URL(server);
  const scheme = base.protocol === "https:" ? "wss:" : "ws:";
  connection?.close();
  connection = null;
  hasConnected = false;
  roomCode = room;
  game.start_network(player);
  connection = createConnection({
    url: `${scheme}//${base.host}/rooms/${encodeURIComponent(room)}/ws?token=${encodeURIComponent(token)}`,
    onMessage: (data) => {
      game.receive_server(data);
      render();
    },
    onState: connectionChanged,
  });
  render();
}
function connectionChanged(state) {
  if (state === "reconnecting") {
    game.take_outgoing();
    game.set_notice("Connection lost. Reconnecting…");
  } else if (state === "connected") {
    // Runs before the first event is applied.
    if (hasConnected) game.connection_resumed();
    hasConnected = true;
  } else if (state === "rejected") {
    forget();
    game.set_notice("The server no longer accepts this room. Create or join a new one.");
  } else if (state === "seat_taken") {
    game.set_notice("This seat was opened elsewhere, so this page stopped.");
  }
  // createConnection reports "connecting" before it has returned.
  if (state !== "connecting" && state !== "closed") render();
}
function flushOutgoing() {
  const payload = game.take_outgoing();
  if (payload && !connection?.send(payload)) {
    game.set_notice("Not sent: the connection is not ready.");
  }
}
window.addEventListener("offline", () => connection?.drop());
window.addEventListener("online", () => connection?.retryNow());
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") connection?.retryNow();
});
function fileFor(piece, owner) {
  const code = pieceFiles[piece];
  if (!code) return null;
  const suffix = owner === "White" ? "W" : "B";
  return `GotG-${code}${suffix}.svg`;
}
function icon(piece, owner) {
  const file = fileFor(piece, owner);
  return file ? `<img src="${boardAssets}${file}" alt="${owner} ${shortNames[piece] ?? "piece"}" draggable="false" />` : `<span class="piece-label">${shortNames[piece] ?? "piece"}</span>`;
}
function boardMarkup(view, deployment, cursor = null, deploymentOwner = "White") {
  const pieces = view ? view.pieces.map((item) => ({ ...item, visible: item.piece.visibility === "visible" ? item.piece.piece : null })) : deployment.map((item) => ({ ...item, owner: deploymentOwner, visible: item.piece }));
  let html = `<table class="board" aria-label="Game board"><thead><tr><th></th>${Array.from({ length: 9 }, (_, col) => `<th scope="col">${String.fromCharCode(65 + col)}</th>`).join("")}</tr></thead><tbody>`;
  for (let row = 7; row >= 0; row--) {
    html += `<tr><th scope="row">${row}</th>`;
    for (let col = 0; col < 9; col++) {
      const piece = pieces.find((item) => item.position.row === row && item.position.col === col);
      const inDeploymentZone = deploymentOwner === "White" ? row <= 2 : row >= 5;
      const unavailable = !view && !inDeploymentZone;
      const highlighted = (cursor && cursor.row === row && cursor.col === col) || (view && selected && selected.row === row && selected.col === col);
      let content = "";
      if (piece) content = piece.visible
        ? icon(piece.visible, piece.owner)
        : `<span class="piece-mask" role="img" aria-label="Hidden opposing piece"><span class="piece-mask-mark" aria-hidden="true">?</span><span class="piece-mask-caption" aria-hidden="true">HIDDEN</span></span>`;
      const label = unavailable
        ? `Unavailable square ${String.fromCharCode(65 + col)}${row}; outside ${deploymentOwner}'s home rows`
        : piece
          ? (piece.visible ? `${piece.owner} ${shortNames[piece.visible] ?? piece.visible}` : "Hidden opposing piece")
          : `Empty square ${String.fromCharCode(65 + col)}${row}`;
      const deploymentClass = view ? "" : inDeploymentZone ? " deployment-legal" : " deployment-unavailable";
      html += `<td><button class="square ${(row + col) % 2 ? "dark" : "light"}${deploymentClass}${highlighted ? " selected" : ""}" data-row="${row}" data-col="${col}" aria-pressed="${Boolean(highlighted)}" aria-label="${label}" ${unavailable ? "disabled" : ""}>${content}</button></td>`;
    }
    html += `</tr>`;
  }
  return `${html}</tbody></table>`;
}
function demoBoardMarkup(frame) {
  const view = {
    viewer: "Local demo",
    pieces: frame.pieces.map((piece) => ({
      id: piece.id,
      owner: piece.owner,
      position: piece.position,
      piece: { visibility: "visible", piece: piece.rank },
    })),
  };
  return boardMarkup(view, []);
}
function stopAutoplayTimer() {
  if (autoplayTimer !== null) window.clearInterval(autoplayTimer);
  autoplayTimer = null;
}
function startAutoplayTimer() {
  if (autoplayTimer !== null) return;
  autoplayTimer = window.setInterval(() => {
    const current = state();
    if (current.phase !== "demo" || current.demo_finished || current.autoplay_step_limit_reached) {
      stopAutoplayTimer();
      render();
      return;
    }
    game.autoplay_step();
    const next = state();
    if (next.demo_finished || next.autoplay_step_limit_reached) stopAutoplayTimer();
    render();
  }, 450);
}
function renderDemo(current) {
  const frame = current.demo_display;
  if (!frame) {
    stopAutoplayTimer();
    app.innerHTML = '<section class="handoff"><h2>Demo unavailable</h2><p>The local display frame could not be loaded.</p><button id="stop-demo">Back to setup</button></section>';
    app.querySelector("#stop-demo").addEventListener("click", () => { game.stop_autoplay(); render(); });
    return;
  }
  const status = frame.state.InProgress;
  const result = frame.state.Finished;
  const candidates = current.demo_candidates;
  const canAdvance = !current.demo_finished && !current.autoplay_step_limit_reached;
  const transition = frame.last_transition;
  const actor = transition?.action?.Move?.player ?? "Agent";
  const eventText = transition
    ? `Last move: ${actor} · ${transition.challenge ?? "no challenge"}`
    : "No moves yet.";
  app.innerHTML = `<section class="match demo-match">
    <div class="board-wrap">${demoBoardMarkup(frame)}</div>
    <aside class="side-panel">
      <h2>Watch two agents play</h2>
      <p>Local demo: both armies and their ranks are visible. Neither agent receives this display frame.</p>
      <p>White · ${escapeHtml(current.autoplay_levels?.[0] ?? "unknown")}<br/>Black · ${escapeHtml(current.autoplay_levels?.[1] ?? "unknown")}<br/>Decision budget · ${current.autoplay_budget}</p>
      <p>${status ? `${status.turn} agent to move` : result ? outcomeLabel(result) : current.demo_finished ? "Game finished." : "Demo stopped."}</p>
      <p>Steps · ${current.autoplay_steps} / ${current.autoplay_step_limit}</p>
      ${candidates
        ? `${["White", "Black"].map((side, index) => `<p>${side} formation · candidate ${candidates[index] + 1} · ${escapeHtml(current.demo_strategies[index])}</p>
      <div class="controls">
        <button id="previous-${side}" ${candidates[index] === 0 ? "disabled" : ""}>Previous</button>
        <button id="next-${side}">Next</button>
      </div>`).join("")}
      <div class="controls">
        <button class="primary" id="begin-demo">Start game</button>
        <button id="stop-demo">Back to setup</button>
      </div>`
        : `<div class="controls">
        ${autoplayTimer === null
          ? `<button class="primary" id="play-demo" ${canAdvance ? "" : "disabled"}>Play</button>`
          : '<button class="primary" id="pause-demo">Pause</button>'}
        <button id="step-demo" ${autoplayTimer !== null || !canAdvance ? "disabled" : ""}>Step</button>
        <button id="stop-demo">Stop demo</button>
      </div>`}
      <p class="notice" role="status">${escapeHtml(current.notice)}</p>
      <p>${escapeHtml(eventText)}</p>
    </aside>
  </section>`;
  app.querySelector("#play-demo")?.addEventListener("click", () => { startAutoplayTimer(); render(); });
  app.querySelector("#pause-demo")?.addEventListener("click", () => { stopAutoplayTimer(); render(); });
  app.querySelector("#step-demo")?.addEventListener("click", () => { game.autoplay_step(); render(); });
  app.querySelector("#begin-demo")?.addEventListener("click", () => { game.start_demo(); startAutoplayTimer(); render(); });
  for (const side of ["White", "Black"]) {
    app.querySelector(`#previous-${side}`)?.addEventListener("click", () => { game.demo_previous_candidate(side); render(); });
    app.querySelector(`#next-${side}`)?.addEventListener("click", () => { game.demo_next_candidate(side); render(); });
  }
  app.querySelector("#stop-demo").addEventListener("click", () => { stopAutoplayTimer(); game.stop_autoplay(); render(); });
}
function outcomeLabel(reason) {
  if (reason === "Draw") return "Draw";
  const [kind, details] = Object.entries(reason ?? {})[0] ?? ["Unknown", {}];
  if (kind === "Resigned") return `${details.player === "White" ? "Black" : "White"} won by resignation`;
  if (kind === "FlagCaptured" || kind === "FlagReachedEnd") return `${details.winner} won`;
  return "Match completed";
}
function renderMatchLibrary() {
  const returnToFinished = state().phase === "finished";
  let library;
  let error = "";
  try { library = matchLibrary.read(); }
  catch (problem) { error = problem.message ?? String(problem); library = { matches: [], invalidCount: 0 }; }
  const selectedMatch = library.matches.find((entry) => entry.id === replayMatchId);
  if (replayMatchId && !selectedMatch) replayMatchId = null;
  if (selectedMatch) {
    const history = selectedMatch.history;
    const step = Math.max(0, Math.min(replayStep, history.events.length));
    replayStep = step;
    const view = step === 0 ? history.initial_view : history.events[step - 1].view;
    const event = step === 0 ? null : history.events[step - 1];
    app.innerHTML = `<section class="match"><div class="board-wrap">${boardMarkup(view, [])}</div><aside class="side-panel"><h2>Match replay</h2><p>${escapeHtml(outcomeLabel(history.final_view.state.Finished))}</p><p>Completed ${escapeHtml(new Date(selectedMatch.completed_at).toLocaleString())}</p><p>Viewing ${view.viewer}'s redacted history</p><p>Step ${step} of ${history.events.length}</p>${event ? `<pre>${escapeHtml(JSON.stringify({ action: event.action, challenge: event.challenge, removed: event.removed, game_over: event.game_over }, null, 2))}</pre>` : "<p>Initial position</p>"}<div class="controls"><button id="replay-back">Back to matches</button><button id="replay-prev" ${step === 0 ? "disabled" : ""}>Previous</button><button id="replay-next" ${step >= history.events.length ? "disabled" : ""}>Next</button></div><button id="delete-match" class="danger">Delete this match</button></aside></section>`;
    app.querySelector("#replay-back").addEventListener("click", () => { replayMatchId = null; render(); });
    app.querySelector("#replay-prev").addEventListener("click", () => { replayStep -= 1; render(); });
    app.querySelector("#replay-next").addEventListener("click", () => { replayStep += 1; render(); });
    app.querySelector("#delete-match").addEventListener("click", () => {
      try {
        matchLibrary.remove(selectedMatch.id);
        replayMatchId = null;
        game.set_notice("Deleted the saved match from this browser.");
        render();
      } catch (problem) { notice.textContent = `Could not delete saved match: ${problem.message ?? String(problem)}`; }
    });
    return;
  }
  const rows = library.matches.map((entry, index) => `<li><strong>${escapeHtml(outcomeLabel(entry.history.final_view.state.Finished))}</strong><p>${escapeHtml(new Date(entry.completed_at).toLocaleString())} · ${escapeHtml(entry.viewer)}'s view</p><button data-open-match="${index}">Replay</button><button data-delete-match="${index}" class="danger">Delete</button></li>`).join("");
  app.innerHTML = `<section class="setup"><h2>Completed matches</h2><p>Saved histories are local to this browser and visible to people who can access this browser profile.</p>${error ? `<p role="alert">Could not read saved matches: ${escapeHtml(error)}</p><button id="clear-match-library">Clear unreadable match data</button>` : ""}${library.invalidCount ? `<p role="alert">Skipped ${library.invalidCount} unsupported or corrupt saved match record(s). Other matches remain available.</p>` : ""}${rows ? `<ul class="match-list">${rows}</ul>` : "<p>No completed matches saved in this browser.</p>"}<button id="back-to-setup">${returnToFinished ? "Back to completed match" : "Back to setup"}</button></section>`;
  app.querySelector("#back-to-setup").addEventListener("click", () => { showingMatchLibrary = false; render(); });
  app.querySelector("#clear-match-library")?.addEventListener("click", () => {
    try { window.localStorage.removeItem(MATCH_LIBRARY_KEY); render(); }
    catch (problem) { notice.textContent = `Could not clear saved matches: ${problem.message ?? String(problem)}`; }
  });
  app.querySelectorAll("[data-open-match]").forEach((button) => button.addEventListener("click", () => {
    replayMatchId = library.matches[Number(button.dataset.openMatch)].id;
    replayStep = 0;
    render();
  }));
  app.querySelectorAll("[data-delete-match]").forEach((button) => button.addEventListener("click", () => {
    try {
      const index = Number(button.dataset.deleteMatch);
      matchLibrary.remove(library.matches[index].id);
      render();
    } catch (problem) { notice.textContent = `Could not delete saved match: ${problem.message ?? String(problem)}`; }
  }));
}
function render() {
  const current = state();
  if (current.phase !== "demo") stopAutoplayTimer();
  document.querySelector(".brand p").textContent = current.phase === "demo"
    ? "Two-agent local demo"
    : "Salpakan · two-player hot-seat";
  document.querySelector(".rule-note").textContent = current.phase === "demo"
    ? "Both armies are visible in this local demo."
    : "The other army stays unknown.";
  if (current.phase !== "deploy") selectedDeployment = null;
  if (current.phase !== "playing") selected = null;
  notice.textContent = current.notice;
  const link = current.network ? connection?.state : null;
  const syncing = (link === "connecting" || link === "reconnecting") && current.phase !== "finished";
  app.setAttribute("aria-busy", String(syncing));
  app.inert = syncing && !showingMatchLibrary;
  if (showingMatchLibrary) { renderMatchLibrary(); return; }
  if ((link === "rejected" || link === "seat_taken") && current.phase !== "finished") {
    app.innerHTML = `<section class="handoff"><h2>Disconnected</h2><p>${escapeHtml(current.notice)}</p><button class="primary" id="back">Back to setup</button></section>`;
    app.querySelector("#back").addEventListener("click", () => window.location.reload());
    return;
  }
  if (current.phase === "setup") {
    app.innerHTML = `<section class="setup"><h2>Set up a match</h2><p>Choose hot-seat play, local practice against intelligence, a two-agent demo, or a server-hosted room.</p><div class="controls"><label>First move (every new match)<select id="first-player"><option>White</option><option>Black</option></select></label></div><hr/><h3>Local hot-seat</h3><div class="controls"><button class="primary" id="start">Local hot-seat</button></div><hr/><h3>Practice against intelligence</h3><div class="controls"><label>Play as<select id="practice-side"><option>White</option><option>Black</option></select></label><label>Intelligence level<select id="practice-level"><option value="practice">Practice</option><option value="standard">Standard</option><option value="strong">Strong</option></select></label><label>Decision budget<select id="practice-budget"><option value="1">Quick (1)</option><option value="32" selected>Balanced (32)</option><option value="128">Thorough (128)</option></select></label><button class="primary" id="start-practice">Start practice</button></div><hr/><h3>Watch two agents play</h3><p>Both armies and their ranks are visible in this local demo.</p><div class="controls"><label>White intelligence<select id="demo-white-level"><option value="practice">Practice</option><option value="standard">Standard</option><option value="strong">Strong</option></select></label><label>Black intelligence<select id="demo-black-level"><option value="practice">Practice</option><option value="standard">Standard</option><option value="strong">Strong</option></select></label><label>Decision budget<select id="demo-budget"><option value="1">Quick (1)</option><option value="32" selected>Balanced (32)</option><option value="128">Thorough (128)</option></select></label><button class="primary" id="start-demo">Start demo</button></div><hr/><h3>Network match</h3><div class="controls"><label>Server URL<input id="server-url" type="url" value="${escapeHtml(new URLSearchParams(window.location.search).get("server") ?? window.location.origin)}"/></label><button id="create-room">Create room</button></div><div class="controls"><label>Room code<input id="room-code" value="${escapeHtml(roomCode)}"/></label><button id="join-room">Join room</button></div><hr/><button id="show-match-library">Completed matches</button></section>`;
    const requestedFirst = new URLSearchParams(window.location.search).get("first_player");
    if (requestedFirst?.toLowerCase() === "black") app.querySelector("#first-player").value = "Black";
    app.querySelector("#start").addEventListener("click", () => { game.start(app.querySelector("#first-player").value); render(); });
    app.querySelector("#start-practice").addEventListener("click", () => {
      game.start_practice(
        app.querySelector("#practice-side").value,
        app.querySelector("#first-player").value,
        app.querySelector("#practice-level").value,
        Number(app.querySelector("#practice-budget").value),
      );
      render();
    });
    app.querySelector("#start-demo").addEventListener("click", () => {
      game.start_autoplay(
        app.querySelector("#first-player").value,
        app.querySelector("#demo-white-level").value,
        app.querySelector("#demo-black-level").value,
        Number(app.querySelector("#demo-budget").value),
      );
      render();
    });
    const seat = rememberedSeat();
    if (seat) {
      app.querySelector(".setup").insertAdjacentHTML("afterbegin", `<div class="controls"><button class="primary" id="rejoin">Rejoin match ${escapeHtml(seat.room)} as ${escapeHtml(seat.player)}</button><button id="forget">Forget it</button></div>`);
      app.querySelector("#rejoin").addEventListener("click", () => openSeat(seat));
      app.querySelector("#forget").addEventListener("click", () => { forget(); render(); });
    }
    app.querySelector("#create-room").addEventListener("click", () => connectNetwork(app.querySelector("#server-url").value, app.querySelector("#first-player").value, ""));
    app.querySelector("#join-room").addEventListener("click", () => connectNetwork(app.querySelector("#server-url").value, app.querySelector("#first-player").value, app.querySelector("#room-code").value));
    app.querySelector("#show-match-library").addEventListener("click", () => { showingMatchLibrary = true; render(); });
  } else if (current.phase === "handoff") {
    app.innerHTML = `<section class="handoff"><h2>Pass the device to ${current.player}</h2><p>The board and ranks are covered until the next player is ready.</p><button class="primary" id="ready">Ready — reveal my view</button></section>`;
    app.querySelector("#ready").addEventListener("click", () => { game.ready(); render(); });
  } else if (current.phase === "deploy") {
    let formations = [];
    let storageError = "";
    try {
      formations = readSavedFormations();
    } catch (error) {
      storageError = error.message ?? String(error);
    }
    const controls = deploymentControls(current);
    const complete = controls.complete;
    const savedOptions = formations.map((formation, index) => {
      const name = typeof formation?.name === "string" ? formation.name : `Invalid formation ${index + 1}`;
      return `<option value="${index}">${escapeHtml(name)}</option>`;
    }).join("");
    app.innerHTML = `<section class="match">
      <div class="board-wrap">${boardMarkup(null, current.deployment, selectedDeployment, current.player)}</div>
      <aside class="side-panel">
        <h2>${current.player} deployment</h2>
        <p>Your layout stays private. Saved formations stay in this browser.</p>
        ${current.practice ? `<p>Against ${escapeHtml(current.intelligence_level)} intelligence · budget ${current.intelligence_budget}</p>` : ""}
        <img class="piece-preview" src="${assets}GotG-${pieceFiles[current.next_piece] ?? "001"}${current.player === "White" ? "W" : "B"}.svg" alt="Current piece" onerror="this.hidden=true" ${complete ? "hidden" : ""}/>
        <p>Next: <strong>${current.next_piece ?? "Complete"}</strong></p>
        <p>Placed: ${current.placed} of 21 · Unplaced: ${controls.unplaced}</p>
        ${current.network ? `<p>Room code: <strong>${escapeHtml(roomCode)}</strong></p>` : ""}
        <p>Automation can ${controls.canAutomate ? "place unplaced pieces or reroll generated placements" : "be used after you leave a piece unplaced"}.</p>
        <div class="controls"><button id="random-deploy" ${!controls.canAutomate ? "disabled" : ""}>Random: Deploy / reroll</button></div>
        <section class="deployment-settings">
          <h3>Smart deployment</h3>
          <p>Changing either setting or choosing Previous/Next applies a Smart deployment to this draft.</p>
          <div class="controls">
            <label>Level<select id="deployment-level">
              <option value="practice" ${current.intelligence_level === "practice" ? "selected" : ""}>Practice</option>
              <option value="standard" ${current.intelligence_level === "standard" ? "selected" : ""}>Standard</option>
              <option value="strong" ${current.intelligence_level === "strong" ? "selected" : ""}>Strong</option>
            </select></label>
            <label>Budget<select id="deployment-budget">
              <option value="1" ${current.intelligence_budget === 1 ? "selected" : ""}>Quick</option>
              <option value="32" ${current.intelligence_budget === 32 ? "selected" : ""}>Balanced</option>
              <option value="128" ${current.intelligence_budget === 128 ? "selected" : ""}>Thorough</option>
            </select></label>
          </div>
          <p>Candidate ${current.candidate_ordinal + 1} · ${escapeHtml(current.candidate_strategy)}</p>
          <div class="controls">
            <button id="previous-smart" ${!controls.previousEnabled ? "disabled" : ""}>Previous</button>
            <button id="next-smart" ${!controls.nextEnabled ? "disabled" : ""}>Next</button>
          </div>
        </section>
        <p class="notice">${complete ? "Select and move any placed piece, or drag it to another home square, to adjust this formation." : "Click an empty square in your three home rows to place the next piece. Select and move any placed piece, or drag it to another home square."}</p>
        ${selectedDeployment ? `<button id="remove-deployment-piece">Remove selected piece…</button>` : ""}
        <section class="formation-controls">
          <h3>Saved formations</h3>
          ${storageError ? `<p role="alert">Could not read saved formations: ${escapeHtml(storageError)}</p><button id="reset-formations">Clear unreadable saved data</button>` : ""}
          <div class="controls">
            <label>Use a saved formation<select id="saved-formation"><option value="">Choose a formation</option>${savedOptions}</select></label>
            <button id="load-formation" ${!formations.length || storageError ? "disabled" : ""}>Load</button>
            <button id="delete-formation" ${!formations.length || storageError ? "disabled" : ""}>Delete</button>
          </div>
          <div class="controls">
            <label>Formation name<input id="formation-name" maxlength="48" autocomplete="off" /></label>
            <button id="save-formation" ${!complete || storageError ? "disabled" : ""}>Save as new</button>
            <button id="overwrite-formation" ${!complete || !formations.length || storageError ? "disabled" : ""}>Overwrite selected</button>
          </div>
        </section>
        <div class="controls">
          <button class="primary" id="continue-deployment" ${!controls.continueEnabled ? "disabled" : ""}>Finalize / Confirm deployment</button>
          <button id="discard-deployment" ${!controls.discardEnabled ? "disabled" : ""}>Discard deployment…</button>
        </div>
      </aside>
    </section>`;
    const selectedFormation = () => {
      const index = selectedFormationIndex(app.querySelector("#saved-formation"));
      return index !== null && index < formations.length ? index : null;
    };
    const fail = (error) => {
      game.set_notice(error.message ?? String(error));
      render();
    };
    app.querySelector("#reset-formations")?.addEventListener("click", () => {
      if (!window.confirm("Clear unreadable saved formation data from this browser?")) return;
      try {
        window.localStorage.removeItem(formationsStorageKey);
        game.set_notice("Unreadable saved formation data was cleared.");
        render();
      } catch (error) {
        fail(error);
      }
    });
    app.querySelector("#random-deploy")?.addEventListener("click", () => {
      game.random_deploy();
      render();
    });
    const updateDeploymentIntelligence = () => {
      setSmartDeploymentSettings(
        game,
        app.querySelector("#deployment-level").value,
        Number(app.querySelector("#deployment-budget").value),
      );
      selectedDeployment = null;
      render();
    };
    app.querySelector("#deployment-level").addEventListener("change", updateDeploymentIntelligence);
    app.querySelector("#deployment-budget").addEventListener("change", updateDeploymentIntelligence);
    app.querySelector("#previous-smart").addEventListener("click", () => {
      navigateSmartDeployment(game, "previous");
      selectedDeployment = null;
      render();
    });
    app.querySelector("#next-smart").addEventListener("click", () => {
      navigateSmartDeployment(game, "next");
      selectedDeployment = null;
      render();
    });
    app.querySelector("#remove-deployment-piece")?.addEventListener("click", () => {
      selectedDeployment = removeSelectedDeploymentPiece(
        game,
        selectedDeployment,
        (message) => window.confirm(message),
      );
      render();
    });
    app.querySelector("#discard-deployment").addEventListener("click", () => {
      if (discardDeployment(game, current.placed, (message) => window.confirm(message))) {
        selectedDeployment = null;
      }
      render();
    });
    app.querySelectorAll(".square").forEach((button) => {
      button.addEventListener("pointerdown", (event) => {
        const from = { row: Number(button.dataset.row), col: Number(button.dataset.col) };
        if (!current.deployment.some((item) => item.position.row === from.row && item.position.col === from.col)) return;
        const targets = deploymentDragTargets(current.deployment, from, current.player);
        activeDrag = { from, source: button, targets, startX: event.clientX, startY: event.clientY, moved: false };
        button.classList.add("drag-source");
        updateDeploymentDragHighlights(app.querySelectorAll(".square"), targets);
        button.setPointerCapture(event.pointerId);
      });
      button.addEventListener("pointermove", (event) => {
        if (activeDrag?.source !== button) return;
        if (Math.hypot(event.clientX - activeDrag.startX, event.clientY - activeDrag.startY) > 6) activeDrag.moved = true;
        const target = document.elementFromPoint(event.clientX, event.clientY)?.closest(".square");
        updateDeploymentDragHighlights(app.querySelectorAll(".square"), activeDrag.targets, target);
      });
      button.addEventListener("pointerup", (event) => {
        if (!activeDrag) return;
        const { from, moved } = activeDrag;
        const target = document.elementFromPoint(event.clientX, event.clientY)?.closest(".square");
        const to = target && { row: Number(target.dataset.row), col: Number(target.dataset.col) };
        activeDrag = null;
        app.querySelectorAll(".square").forEach((square) => square.classList.remove("drag-source"));
        updateDeploymentDragHighlights(app.querySelectorAll(".square"), []);
        if (!moved) return;
        suppressClickAfterDrag = true;
        window.setTimeout(() => { suppressClickAfterDrag = false; }, 0);
        if (dragDeploymentPiece(game, current.deployment, from, to, current.player)) {
          selectedDeployment = null;
          render();
        }
      });
      button.addEventListener("pointercancel", () => {
        if (!activeDrag) return;
        activeDrag = null;
        app.querySelectorAll(".square").forEach((square) => square.classList.remove("drag-source"));
        updateDeploymentDragHighlights(app.querySelectorAll(".square"), []);
      });
      button.addEventListener("click", () => {
      if (suppressClickAfterDrag) { suppressClickAfterDrag = false; return; }
      const row = Number(button.dataset.row), col = Number(button.dataset.col);
      selectedDeployment = clickDeploymentSquare(
        game,
        current.deployment,
        selectedDeployment,
        row,
        col,
      );
      render();
      });
    });
    app.querySelector("#load-formation").addEventListener("click", () => {
      const index = selectedFormation();
      if (index === null) return;
      try {
        game.load_formation_json(JSON.stringify(formations[index]));
        selectedDeployment = null;
        render();
      } catch (error) {
        fail(error);
      }
    });
    app.querySelector("#save-formation").addEventListener("click", () => {
      try {
        const name = app.querySelector("#formation-name").value.trim();
        const saved = readSavedFormations();
        if (saved.some((formation) => typeof formation?.name === "string" && formation.name.toLocaleLowerCase() === name.toLocaleLowerCase())) {
          throw new Error("A formation with that name already exists. Choose another name or overwrite the selected formation.");
        }
        saved.push(JSON.parse(game.save_formation_json(name)));
        writeSavedFormations(saved);
        game.set_notice(`Saved formation “${name}” in this browser.`);
        render();
      } catch (error) {
        fail(error);
      }
    });
    app.querySelector("#overwrite-formation").addEventListener("click", () => {
      try {
        const index = selectedFormation();
        if (index === null) throw new Error("Choose a saved formation to overwrite.");
        const name = app.querySelector("#formation-name").value.trim() || formations[index].name;
        const duplicate = formations.some((formation, otherIndex) => otherIndex !== index && typeof formation?.name === "string" && formation.name.toLocaleLowerCase() === name.toLocaleLowerCase());
        if (duplicate) throw new Error("Another formation already uses that name.");
        formations[index] = JSON.parse(game.save_formation_json(name));
        writeSavedFormations(formations);
        game.set_notice(`Updated saved formation “${name}”.`);
        render();
      } catch (error) {
        fail(error);
      }
    });
    app.querySelector("#delete-formation").addEventListener("click", () => {
      try {
        const index = selectedFormation();
        if (index === null) throw new Error("Choose a saved formation to delete.");
        const [deleted] = formations.splice(index, 1);
        writeSavedFormations(formations);
        game.set_notice(`Deleted saved formation “${String(deleted?.name ?? "Invalid formation")}".`);
        render();
      } catch (error) {
        fail(error);
      }
    });
    app.querySelector("#continue-deployment")?.addEventListener("click", () => {
      game.continue_deployment();
      flushOutgoing();
      render();
    });
  } else if (current.phase === "waiting") {
    app.innerHTML = `<section class="handoff"><h2>Waiting for the other player</h2><p>Room code: <strong>${escapeHtml(roomCode)}</strong></p><p>${escapeHtml(current.notice)}</p></section>`;
  } else if (current.phase === "demo") {
    renderDemo(current);
  } else {
    const view = current.view;
    if (current.phase === "finished") {
      const result = view.state.Finished;
      const canRevealPieces = !Object.prototype.hasOwnProperty.call(result, "Resigned");
      let historyNotice = "";
      if (current.network) {
        try {
          const saved = saveCompletedHistory();
          if (saved) {
            forget();
            connection?.close();
          }
          historyNotice = saved
            ? "Your redacted match history was saved in this browser."
            : "Waiting for your redacted match history from the server…";
        } catch (problem) {
          historyNotice = `The match ended, but its history could not be saved: ${problem.message ?? String(problem)}`;
        }
      }
      app.innerHTML = `<section class="handoff"><h2>Game over</h2><p>${escapeHtml(JSON.stringify(result))}</p><p>${escapeHtml(historyNotice)}</p><button id="finished-history">Open completed matches</button>${canRevealPieces ? '<button class="primary" id="reveal">Reveal surviving pieces</button>' : ""}</section>`;
      app.querySelector("#finished-history").addEventListener("click", () => { showingMatchLibrary = true; render(); });
      app.querySelector("#reveal")?.addEventListener("click", () => {
        app.innerHTML = `<pre class="side-panel">${escapeHtml(JSON.stringify(view.pieces, null, 2))}</pre>`;
      });
      return;
    }
    const status = view.state.InProgress;
    app.innerHTML = `<section class="match"><div class="board-wrap">${boardMarkup(view, [])}</div><aside class="side-panel"><h2>${current.practice ? `Practice against ${escapeHtml(current.intelligence_level)} intelligence` : `Your view: ${view.viewer}`}</h2><p>${status ? `${status.turn} to move` : "Game over"}</p><div class="controls">${current.practice ? "" : status?.pending_draw ? `<button id="accept">Accept draw</button><button id="decline">Decline draw</button>` : `<button id="draw">Offer draw</button>`}<button id="resign">Resign</button></div><p class="notice">${escapeHtml(current.notice)}</p><p>Click one of your pieces, then an adjacent square.</p>${view.state.Finished ? `<strong>Result: ${JSON.stringify(view.state.Finished)}</strong>` : ""}</aside></section>`;
    const squares = [...app.querySelectorAll(".square")];
    const clearDrag = () => {
      squares.forEach((square) => square.classList.remove("drag-source", "drag-target", "drag-hover"));
      activeDrag = null;
    };
    squares.forEach((button) => {
      button.addEventListener("pointerdown", (event) => {
        const from = { row: Number(button.dataset.row), col: Number(button.dataset.col) };
        const piece = view.pieces.find((item) => item.position.row === from.row && item.position.col === from.col);
        if (!piece || piece.owner !== view.viewer || piece.piece.visibility !== "visible" || status?.turn !== view.viewer) return;
        activeDrag = { from, source: button, startX: event.clientX, startY: event.clientY, moved: false };
        button.classList.add("drag-source");
        for (const target of squares) {
          const to = { row: Number(target.dataset.row), col: Number(target.dataset.col) };
          if (game.can_move_to(from.row, from.col, to.row, to.col)) target.classList.add("drag-target");
        }
        button.setPointerCapture(event.pointerId);
      });
      button.addEventListener("pointermove", (event) => {
        if (activeDrag?.source !== button) return;
        if (Math.hypot(event.clientX - activeDrag.startX, event.clientY - activeDrag.startY) > 6) activeDrag.moved = true;
        const target = document.elementFromPoint(event.clientX, event.clientY)?.closest(".square");
        squares.forEach((square) => square.classList.toggle("drag-hover", square === target && square.classList.contains("drag-target")));
      });
      button.addEventListener("pointerup", (event) => {
        if (!activeDrag) return;
        const { from, moved } = activeDrag;
        const target = document.elementFromPoint(event.clientX, event.clientY)?.closest(".square");
        const to = target && { row: Number(target.dataset.row), col: Number(target.dataset.col) };
        const legal = moved && to && game.can_move_to(from.row, from.col, to.row, to.col);
        clearDrag();
        if (!moved) return;
        suppressClickAfterDrag = true;
        window.setTimeout(() => { suppressClickAfterDrag = false; }, 0);
        if (legal) {
          game.move_piece(from.row, from.col, to.row, to.col);
          flushOutgoing();
          render();
        }
      });
      button.addEventListener("pointercancel", () => { if (activeDrag) clearDrag(); });
      button.addEventListener("click", () => {
      if (suppressClickAfterDrag) { suppressClickAfterDrag = false; return; }
      const row = Number(button.dataset.row), col = Number(button.dataset.col);
      if (selected) {
        const target = view.pieces.find((item) => item.position.row === row && item.position.col === col);
        if (target?.owner === view.viewer) {
          selected = null;
          notice.textContent = "Your own piece occupies that square.";
          return;
        }
        const from = selected;
        selected = null;
        game.move_piece(from.row, from.col, row, col);
        flushOutgoing();
        render();
        return;
      }
      const piece = view.pieces.find((item) => item.position.row === row && item.position.col === col);
      if (piece && piece.owner === view.viewer && piece.piece.visibility === "visible" && status?.turn === view.viewer) {
        selected = { row, col };
        render();
        notice.textContent = "Choose an adjacent destination.";
      }
      });
    });
    app.querySelector("#draw")?.addEventListener("click", () => { game.offer_draw(); flushOutgoing(); render(); });
    app.querySelector("#accept")?.addEventListener("click", () => { game.respond_draw(true); flushOutgoing(); render(); });
    app.querySelector("#decline")?.addEventListener("click", () => { game.respond_draw(false); flushOutgoing(); render(); });
    app.querySelector("#resign")?.addEventListener("click", () => {
      if (window.confirm(`Resign from the match as ${view.viewer}?`)) {
        game.resign();
        flushOutgoing();
        render();
      }
    });
  }
}
function escapeHtml(text) { return String(text).replace(/[&<>"']/g, (char) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[char]); }
