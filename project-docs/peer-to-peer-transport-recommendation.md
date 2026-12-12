# Peer-to-Peer Transport Recommendation

> **FUTURE DESIGN RECOMMENDATION — NOT IMPLEMENTED OR SCHEDULED**
>
> Keep this note as a reference if GotG later prioritizes direct device-to-device multiplayer. It does not change the current WebSocket-based client/server architecture or commit the project to a protocol, dependency, or delivery date.

## Recommendation

Treat peer-to-peer networking as a transport option that can serve every client type, while allowing product investment to focus primarily on `gotg-web` if that is where commercialization and user growth are most promising. TUI and desktop remain valid consumers of the shared protocol and transport-facing APIs, but this direction does not require feature parity or equal ongoing investment.

Keep the game protocol and rules independent from the transport. A future client should be able to carry the existing versioned `gotg-protocol` messages over the current WebSocket connection or an appropriate peer transport without moving game rules into the UI or transport adapter.

## Keep three design questions separate

### Transport

The transport carries commands and server or peer events. Current clients use WebSocket connections to the authoritative `gotg-server`; browser networking is performed by JavaScript, and native connection support is in `gotg-client`.

Future options may include:

- **HTTP-style requests over WebRTC data channels.** A wrapper such as [peerfetch](https://github.com/ambianic/peerfetch) presents fetch-like request/response behavior over a peer data channel. For GotG's game events, a small message transport over a data channel may be simpler than emulating HTTP unless HTTP semantics provide a concrete benefit.
- **WebRTC data channels directly.** These can carry GotG's JSON protocol messages between peers. WebRTC still needs connection negotiation and ICE candidate exchange. A signaling channel can coordinate that setup even when game data later travels directly between devices. STUN can help establish direct paths; TURN can relay data when a direct path is unavailable.
- **Local browser peer APIs.** The [WICG Local Peer-to-Peer API](https://wicg.github.io/local-peer-to-peer/) explores browser-to-browser communication on a local communication medium and includes out-of-band discovery options such as QR codes. It is a draft community proposal, not a stable cross-browser API, and is relevant only to browser clients.
- **Native peer transports.** TUI and desktop would need a native implementation compatible with the chosen wire protocol and peer topology. A browser-only API must not become a required dependency of shared Rust crates.

Keep any transport interface narrow: send a versioned client message, receive versioned server/game messages, and report connection lifecycle. Do not put transport-specific concepts in `gotg-core`.

### Topology and discovery

Support both the existing centralized server topology and, if later justified, a peer-hosted topology. A QR code is an invitation and discovery mechanism; it may carry a room identifier or bootstrap information, but it does not itself provide the signaling exchange or guarantee connectivity.

For WebRTC, peers must exchange offers, answers, and ICE candidates through some signaling channel. That channel might be a small service or a temporary use of an existing service. An explicitly out-of-band QR exchange is another possibility, but it requires both peers to exchange connection data and must account for candidate gathering and QR payload size. The Local Peer-to-Peer proposal explores browser local discovery without a central coordination server, but its API is not yet a dependable production baseline.

Direct connectivity is not guaranteed on every network. A future design should state whether the product requires same-LAN operation, internet connectivity through NAT traversal, or a relay fallback. Avoid describing a mode as fully serverless if it still relies on hosted signaling or relay infrastructure.

### Authority and trust

Changing transport does not decide who owns the authoritative game state. The current server holds the full board, applies actions through `gotg-core`, and gives each player a redacted view.

If a player's device becomes the game host, it also acts as the arbiter and can inspect both deployments. The other player must trust that host not to cheat. A design with neither peer trusted as arbiter would need a separate way to enforce legal moves and protect hidden ranks; transport encryption alone does not solve that problem.

Keep the neutral authoritative server mode available unless product and threat-model decisions explicitly replace it. A peer-hosted mode may be offered as a separate trust model for play among users who accept it.

## Client investment and shared-code boundaries

- Prioritize `gotg-web` for future product-facing transport exploration when its responsive/PWA direction has the strongest commercial potential.
- Keep `gotg-protocol` usable across browser, TUI, desktop, and third-party clients. Transport-independent messages should not encode browser-only assumptions.
- Put reusable, UI-neutral session behavior in `gotg-client` only when multiple clients benefit. Keep browser WebRTC APIs in the web host or its adapter; keep native networking in native-capable crates.
- TUI and desktop may continue to use the existing hosted-server transport or adopt a peer transport independently. No shared feature-parity commitment follows from this recommendation.
- Keep `gotg-core` deterministic and transport-neutral. It remains the rules and state-transition layer, not a networking implementation.

## Suggested decision path when this becomes active work

1. Choose the user-facing mode: hosted neutral server, trusted player-host, or both.
2. Define the network assumptions: local network, internet-wide NAT traversal, and whether TURN or another relay is acceptable.
3. Decide the signaling and invitation flow, including what a QR code contains and how users join without a camera.
4. Define a narrow transport contract around existing versioned protocol messages; preserve the WebSocket implementation as a working option.
5. Prototype `gotg-web` first if it remains the primary product surface, then assess which native clients have a concrete use case for the same peer topology.
6. Review hidden-rank privacy, host trust, reconnect behavior, abuse controls, and release compatibility before treating peer-hosted play as equivalent to server-authoritative play.

## References

- [peerfetch: Peer-to-peer HTTP over WebRTC](https://github.com/ambianic/peerfetch)
- [WICG Local Peer-to-Peer API proposal](https://wicg.github.io/local-peer-to-peer/)
- [MDN: WebRTC connectivity, signaling, and ICE candidates](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API/Connectivity)
- [MDN: WebRTC API and data channels](https://developer.mozilla.org/en-US/docs/Web/API/WebRTC_API)
