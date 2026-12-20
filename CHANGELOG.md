# Changelog

This file records released behavior and meaningful changes planned for the next release. `Unreleased` describes work present in the repository but not yet published. The current candidate for that release is `0.2.0`; the release number is not final until the release is prepared.

## Unreleased — candidate `0.2.0`

### Added

- Canonical game actions, accepted-action recording, deterministic replay, validated private archives, and player-specific public match histories.
- Player-view legal-move guidance and reproducible deployment randomization.
- Resignation across the rules engine, protocol, server, and reference clients.
- Versioned saved formations in the web client, validated before use and stored locally.
- Player-specific completed-match histories delivered by the server and a browser-local match library with replay and deletion.
- Architecture, development, operations, and quickstart documentation for the expanded workspace.

### Compatibility

- The wire protocol moved from version 1 in `v0.1.3` to version 3. Version 2 added resignation; version 3 adds player-specific completed-match history delivery. The protocol does not negotiate versions, so clients and server must use the same version.
- Workspace crates and the npm package are intended to share the release version. Update internal crate dependency requirements when preparing the coordinated release.

### Not included

- Engine Intelligence, AI opponents, agent-versus-agent demos, guided onboarding, and an in-app rank/rules guide remain proposed work. See [the Engine Intelligence sketch](project-docs/engine-intelligence-sketch.md).
- Time controls, cloud history sync, and durable server-side room or match storage are not part of this change set.

## `v0.1.3` — current 0.1.x baseline

The latest tagged 0.1.x release provides the classic rules engine and setup validation, shared client and versioned protocol v1, hot-seat and network play, an authoritative room server, TUI, native desktop and browser clients, and shared piece artwork. Room state is held in server memory. The README at the tag documents the user-facing baseline and startup flows.

The 0.1.x line is pre-1.0. It should not be read as a guarantee that every public API or wire contract is stable; the next release notes should call out compatibility changes explicitly.
