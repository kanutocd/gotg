# GotG implementation plan: reconnect, TLS and device-to-device play

@kanutocd · Draft, 28 December 2026 · based on `main` at `8fa71b3` (0.3.4)

## Summary

Reconnect and TLS are well bounded and can ship as patch releases. Device-to-device play is the main feature of 0.4.0. Room creation limits apply to today’s server. The room model, storage and ammo belong to a broader design and are not part of 0.4.0.

| Order | Work | Protocol change | Target |
| --- | --- | --- | --- |
| 1 | Browser reconnect, plus the related server and native fixes | None | 0.3.5 |
| 2 | TLS for native clients | None | 0.3.6 |
| 3 | Device-to-device match on the same network | To confirm in the spike | 0.4.0 |
| 4 | Room creation limits | None | 0.4.0 |

## 1. Browser reconnect

**Today:** `ui.js` opens one WebSocket and `onclose` only sets a notice. Credentials live in a local variable, so a reload loses the seat. The server already accepts the same token again.

### Gaps to close along the way

- **Rejected tokens loop.** By code reading, the native client treats the server’s error as a successful connection, resets its backoff and retries about every 500 ms. This happens after a server restart or room expiry.
- **Completed history can be lost.** Reconnecting to a finished match sends only the view, not `CompletedHistory`.
- **Duplicate tabs would fight.** A newer connection replaces the older one. With auto-reconnect, the two would keep displacing each other.
- **Half-open sockets go unnoticed.** The server sends no pings.

### Tasks

1. **Server:** close with code 4001 for an invalid room or token, and 4002 when a newer connection takes the seat. Close codes avoid a protocol version bump.
2. **Server:** resend `CompletedHistory` on connect when the match is finished.
3. **Server:** ping every 20 s and drop a connection after two missed pongs.
4. **Native client:** stop retrying on 4001 and 4002, and show why.
5. **Browser:** move the socket logic into `connection.mjs` with states `connecting`, `connected`, `reconnecting` and `closed`. Back off from 500 ms to 10 s with jitter.
6. **Browser:** clear `pendingPayload` on disconnect. A move whose delivery is uncertain must never be replayed.
7. **Browser:** disable actions until the first authoritative event arrives after reconnecting.
8. **Browser:** keep server URL, room code, side and token in `sessionStorage`, and offer “Rejoin match” after a reload. Clear it when the player leaves or the match is finished and saved.
9. **Browser:** retry at once on the `online` and `visibilitychange` events.

### Acceptance

- Dropping the network during deployment, a turn, a pending draw and game end recovers to the server’s state.
- A reload keeps the same seat. An unsubmitted deployment draft may be lost; one kept in memory survives a socket drop.
- A restarted server produces one clear message and no retry loop.
- Tests cover `connection.mjs` with a fake socket, and the server’s close codes and history resend.

## 2. TLS for native clients

**Today:** `http_request` writes HTTP by hand over `TcpStream` and accepts only `http://`. The WebSocket URL is built by replacing that prefix with `ws://`.

**Approach:** clients speak TLS, and the server stays plain HTTP behind a TLS-terminating reverse proxy.

### Tasks

1. Parse the server URL with the `url` crate. Accept `http` and `https`, default ports included, and reject everything else.
2. Replace `http_request` with `ureq` using rustls. Add connect and read timeouts, and do not follow a redirect from `https` to `http`.
3. Enable a rustls feature on `tokio-tungstenite` and derive `wss://` from `https://`.
4. Use the operating system’s trust store, so private certificate authorities work.
5. Percent-encode the room code in request paths.
6. Warn when `http://` points at a host other than loopback.
7. Document a reverse proxy example, including WebSocket upgrade and keeping `token` out of access logs.

**First step:** a short spike to confirm `ureq` and `tokio-tungstenite` share one rustls version and crypto provider, and that release builds pass on every target.

### Acceptance

- TUI and desktop create, join, play and reconnect through an HTTPS proxy.
- An invalid or expired certificate fails with a readable error. There is no “skip verification” switch.
- Local `http://127.0.0.1:3000` still works.

## 3. Device-to-device match (same network)

Two players sitting close together play over WebRTC on the same network, with no `gotg-server`. It covers desktop, TUI and web, and replaces local hot-seat once it works. Internet play, STUN and TURN are out of scope. To keep that path open, the handshake is a replaceable step, and the STUN and TURN server list is configuration, empty on a local network.

- **Connecting:** a desktop or TUI host shows an address and QR code and runs a one-time handshake endpoint protected by a single-use secret.
- **Browser hosting:** a browser cannot listen for connections, so the two players exchange offer and answer by scanning or pasting.
- **Referee:** the host runs the same match logic as the server, moved into a transport-free crate that also builds for Wasm.
- **Trust:** the host’s device holds both armies. The UI says so, and these matches never stake ammo.

Stages:

1. Spike: connect native to native, then native to browser, including how a browser reaches a LAN host.
2. Extract the match logic from `gotg-server` into the referee crate.
3. Desktop and TUI, then web.
4. Remove hot-seat.

Some guest and public Wi-Fi networks block devices from reaching each other. A phone hotspot is the fallback to document.

## 4. Room creation limits

**Today:** there is a cap of 1,024 rooms, a 24-hour idle limit and no rate limit, so one script can fill the server. In this section a room means today’s room: one match with two seats. The limits change nothing about that model or the protocol.

- Token-bucket limits per client IP on create and join. Trust forwarded-address headers only from a configured proxy.
- A limit on live rooms per IP.
- A short lifetime (for example 10 minutes) for rooms nobody else joins.
- A distinct “server at capacity” error. Today it reuses “room already has two players”.

None of this depends on the room redesign, so it can ship earlier if the server is publicly reachable before 0.4.0.
