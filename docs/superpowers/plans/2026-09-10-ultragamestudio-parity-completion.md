# UltraGameStudio parity completion plan

**Goal:** Audit the complete desktop product against the approved parity design and pinned UltraGameStudio snapshot, then close the highest-value verified gaps without weakening GameStudio-CodexKIT safety boundaries.

**Spec:** `docs/superpowers/specs/2026-09-09-ultragamestudio-parity-vertical-slice-design.md`

## Global constraints

- Work in the current dirty `dev/app` checkout and preserve every unrelated tracked or untracked change.
- Treat `.research/repos/UltraGameStudio` as read-only at commit `6ec4cf7d3775ba4663534238e431296b37b6c446`; do not clone, fetch, pull, checkout, or edit it.
- Keep reusable backend code only under root `backend/`; never create `app/backend/`.
- English is canonical/default and Vietnamese must retain exact visible-string and placeholder parity.
- Use strict TDD for new or changed behavior: observe focused RED, implement minimum GREEN, and rerun focused verification.
- No generic shell/filesystem/network IPC, credential access, real-provider calls, service/database/Unity mutation, installer execution, destructive cleanup, commit, or push.
- Three sidecars may implement in parallel only within disjoint active write assignments. Root owns shared DTOs, bridge, Tauri host, App wiring, integration, and final verdict.

## Task 1: Three-lane parity audit and bounded implementation

Run three independent lanes concurrently:

1. Backend process/tool-broker lane audits and closes process, provider-loop, and broker gaps only.
2. UI lane audits pinned upstream interaction patterns and closes the highest-value presentation/interaction gaps only.
3. i18n/provenance/tests lane audits English/Vietnamese parity, provenance accuracy, originality boundaries, and executable coverage only.

Each lane must produce a requirement inventory classified as `Verified complete`, `Verified gap`, `BLOCKED evidence`, or `Intentional divergence`, plus a report of files changed and exact RED/GREEN commands. A lane must not change a shared contract; it records a root-integration request instead.

## Task 2: Root contract integration

Root reviews all lane reports, resolves only shared DTO/IPC/App wiring needed by accepted lane changes, and records each ruling with its cost if wrong. New shared behavior follows TDD.

## Task 3: Independent review and fresh verification

Review each lane against its brief, fix Critical/Important findings through the owning implementer, then run a whole-product review. Run focused commands first, followed by frontend, Rust, Python, repository gates, originality, package, and bounded visual verification. Keep unavailable real-provider, hosted-CI, privileged-reparse, native-screen-reader, and lifecycle evidence `BLOCKED`.

