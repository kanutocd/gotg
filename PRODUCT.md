# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

Rust workspace with terminal, native egui desktop, and browser WebAssembly clients; shared game client and versioned protocol.

## Users

Two people playing Game of the Generals (Salpakan) locally or through a multiplayer server.

## Product Purpose

Provide a playable implementation of Salpakan with correct rules and hidden opponent ranks. Success means players can deploy armies, take turns, resolve challenges, and reach a game result without exposing hidden information.

## Capabilities and Constraints

- The core owns authoritative game rules and complete board state.
- Clients receive only the viewer's redacted player view.
- The local terminal client supports pass-the-device hot-seat play.
- Native desktop and browser clients use the shared Rust client and versioned protocol.
- Setup uses the exact 21-piece roster and each player's home zone.

## Evidence on Hand

The repository contains the Rust game core, protocol, server, client adapter, and terminal application. No external brand assets or user research are provided.

## Product Principles

- Enforce rules in the shared game core.
- Keep opponent ranks private in every client surface.
- Make local and network play use the same protocol and game behavior.
- Keep interaction usable with keyboard input and visible status feedback.
