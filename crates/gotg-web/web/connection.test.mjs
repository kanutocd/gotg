import assert from "node:assert/strict";
import test from "node:test";

import { createConnection } from "./connection.mjs";

function setup() {
  const sockets = [];
  const timers = [];
  const states = [];
  const messages = [];
  class FakeSocket {
    readyState = 1;
    sent = [];
    constructor() {
      sockets.push(this);
    }
    send(payload) {
      this.sent.push(payload);
    }
    close() {
      this.readyState = 3;
    }
  }
  const connection = createConnection({
    url: "ws://example",
    onMessage: (data) => messages.push(data),
    onState: (state) => states.push(state),
    WebSocketImpl: FakeSocket,
    setTimer: (run, delay) => timers.push({ run, delay }),
    clearTimer: () => {},
    random: () => 1,
  });
  return { connection, sockets, timers, states, messages };
}

test("sends only after the server has spoken, and never replays", () => {
  const { connection, sockets, timers } = setup();
  assert.equal(connection.send("early"), false);
  sockets[0].onmessage({ data: "view" });
  assert.equal(connection.send("move"), true);
  sockets[0].onclose({ code: 1006 });
  assert.equal(connection.send("lost"), false);
  timers[0].run();
  sockets[1].onmessage({ data: "view" });
  assert.deepEqual(sockets[1].sent, []);
});

test("backs off up to ten seconds and resets once resynchronized", () => {
  const { sockets, timers } = setup();
  for (let i = 0; i < 7; i += 1) {
    sockets[i].onclose({ code: 1006 });
    timers[i].run();
  }
  assert.deepEqual(timers.map((t) => t.delay), [500, 1000, 2000, 4000, 8000, 10000, 10000]);
  sockets[7].onmessage({ data: "view" });
  sockets[7].onclose({ code: 1006 });
  assert.equal(timers[7].delay, 500);
});

for (const [code, state] of [[4001, "rejected"], [4002, "seat_taken"]]) {
  test(`does not retry after close code ${code}`, () => {
    const { connection, sockets, timers, states } = setup();
    sockets[0].onclose({ code });
    assert.equal(states.at(-1), state);
    connection.retryNow();
    assert.equal(timers.length, 0);
    assert.equal(sockets.length, 1);
  });
}

test("a dropped or closed socket can no longer deliver events", () => {
  const { connection, sockets, messages } = setup();
  connection.drop();
  sockets[0].onmessage({ data: "stale" });
  connection.retryNow();
  connection.close();
  sockets[1].onmessage({ data: "stale" });
  assert.deepEqual(messages, []);
});
