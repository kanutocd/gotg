// Room socket with reconnect. It never queues or replays commands: after a
// drop, the server's first event is the authority on what happened.

export const CLOSE_INVALID_CREDENTIALS = 4001;
export const CLOSE_SEAT_TAKEN = 4002;
const FIRST_DELAY = 500;
const MAX_DELAY = 10000;

/**
 * States passed to onState: "connecting", "connected" (first server event
 * received), "reconnecting", then "rejected", "seat_taken" or "closed".
 */
export function createConnection({
  url,
  onMessage,
  onState,
  WebSocketImpl = globalThis.WebSocket,
  setTimer = (run, delay) => setTimeout(run, delay),
  clearTimer = (timer) => clearTimeout(timer),
  random = Math.random,
}) {
  let socket = null;
  let timer = null;
  let delay = FIRST_DELAY;
  let state = "connecting";
  let done = false;

  const change = (next) => {
    state = next;
    onState(next);
  };

  function open() {
    timer = null;
    const current = new WebSocketImpl(url);
    socket = current;
    current.onmessage = (event) => {
      if (current !== socket) return;
      if (state !== "connected") {
        delay = FIRST_DELAY;
        change("connected");
      }
      onMessage(event.data);
    };
    current.onclose = (event) => {
      if (current !== socket) return;
      socket = null;
      if (event.code === CLOSE_INVALID_CREDENTIALS) return finish("rejected");
      if (event.code === CLOSE_SEAT_TAKEN) return finish("seat_taken");
      retry();
    };
  }

  function retry() {
    // Jitter keeps both players from returning in the same instant.
    timer = setTimer(open, delay * (0.5 + random() / 2));
    delay = Math.min(delay * 2, MAX_DELAY);
    change("reconnecting");
  }

  function finish(reason) {
    done = true;
    if (timer !== null) clearTimer(timer);
    timer = null;
    change(reason);
  }

  function abandon() {
    const current = socket;
    socket = null;
    current?.close();
  }

  onState(state);
  open();

  return {
    get state() {
      return state;
    },
    /** Returns false, and drops the payload, unless the server is in sync. */
    send(payload) {
      if (state !== "connected" || socket?.readyState !== 1) return false;
      socket.send(payload);
      return true;
    },
    /** The browser reports the network is gone: do not wait for the socket. */
    drop() {
      if (done || !socket) return;
      abandon();
      retry();
    },
    retryNow() {
      if (done || timer === null) return;
      clearTimer(timer);
      delay = FIRST_DELAY;
      open();
    },
    close() {
      if (done) return;
      abandon();
      finish("closed");
    },
  };
}
