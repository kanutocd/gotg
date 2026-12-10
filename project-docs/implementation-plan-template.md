# [Feature] Implementation Plan

> **PROPOSED — TARGET: [MVP 2 / post-MVP 1 / TBD]**
>
> This is a candidate plan. It describes neither implemented behavior nor a release commitment.

## Goal

Describe the user or system outcome this work should deliver and why it matters.

## Current codebase baseline

State the relevant behavior that exists now. Use concrete crate/API references and distinguish verified current behavior from assumptions. Link to [the architecture](architecture.md) for system boundaries; do not copy its general constraints here.

## Scope

### In scope

- [Feature-specific outcome or capability]

### Out of scope

- [Related work intentionally deferred]

## Feature-specific constraints and decisions

Record constraints unique to this feature. For general rules about core ownership, privacy boundaries, client independence, determinism, and engineering workflow, follow [`AGENTS.md`](../AGENTS.md) and [the architecture](architecture.md).

## Proposed design

Describe the main API, data flow, state changes, and trust boundaries. List affected crates and explain the role of each. Label any unverified design assumption.

| Crate or component | Proposed change |
| --- | --- |
| `[crate]` | `[responsibility/change]` |

## Implementation phases

### Phase 1: [Reviewable outcome]

- **Changes:** [Concrete work, including affected crates]
- **Dependencies:** [Prior phases or external decisions]
- **Acceptance criteria:** [Observable behavior and invariants]
- **Verification:** [Focused tests, checks, fixtures, or manual review]

### Phase 2: [Reviewable outcome]

- **Changes:** [Concrete work]
- **Dependencies:** [Prior phases or external decisions]
- **Acceptance criteria:** [Observable behavior and invariants]
- **Verification:** [Focused tests, checks, fixtures, or manual review]

<!-- Add or remove phases to fit the feature. Keep each phase independently reviewable. -->

## Compatibility and rollout

Describe API and protocol compatibility, versioning, data migration, deployment order, and how older or independently maintained clients behave. State when a coordinated release is necessary; do not assume all reference clients must gain feature parity.

## Privacy and security review

Identify sensitive data, who may hold it, and what is exposed at client boundaries. State how tests or payload inspection will prove the required privacy behavior.

## Risks and open decisions

- [Risk, uncertainty, or decision owner]

## Completion checks

List feature-specific checks. Follow the repository verification commands in `AGENTS.md`; do not copy the general workspace checklist unless this feature needs an additional target-specific command.

## Status updates

When implementation begins, update the status and record completed phases. When delivered, verify the code before labeling the feature implemented. Update [the architecture](architecture.md) only when the implemented work changes durable system boundaries or decisions; keep this feature plan independent of the architecture document.
