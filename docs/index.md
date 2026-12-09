---
title: Game of the Generals
description: Play Salpakan locally or online with the Rust clients.
---

# Game of the Generals

**Game of the Generals**, also known as **Salpakan**, is a two-player strategy
game. Each player arranges an army of 21 hidden-rank pieces, then tries to
capture the opposing Flag or move their own Flag to the far edge of the board.

This project provides a command-line client, a native desktop client, a browser
client, and an optional server for online matches. In hot-seat play, the game
covers the board while the players pass the device so each player can see only
their own ranks. In an online match, the server performs the referee role and
sends each player a view with opposing ranks hidden.

## Choose how to play

- [Quick start](quickstart.md) — build and run a client from the source checkout.
- [Rules](rules.md) — deployment, movement, challenges, and winning.
- [Browser demo](browser-demo.md) — open the static browser client or run it locally.
- [Online play and operations](operations.md) — run a server and connect clients.
- [Development](development.md) — build, check, and document the project.

!!! tip "Just want to try the browser client?"

    [Open the browser demo](demo/web "Opens in another tab"){:target="_blank" rel="noopener"} when the demo has been published with the
    documentation site. It supports local hot-seat play without a game server.
