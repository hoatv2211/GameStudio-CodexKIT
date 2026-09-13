# Game Studio desktop application

Game Studio is a Windows-first Tauri 2 application for local, evidence-oriented game-development sessions. The React shell provides project and session navigation, a central AI work surface, bounded Files/Changes/Results context, Settings, and a Backend health page. English (`en-US`) is the default UI locale and Vietnamese (`vi-VN`) is selectable at runtime.

The reusable Rust implementation lives in the root `backend/` crate. `app/src-tauri/` is the thin native host that resolves app-data and bundled catalog paths, emits typed task events, and maps the renderer's bounded IPC requests to the in-process backend. The Cargo workspace and release output are rooted one directory above `app/`.

## Typed command surface

The native host exposes only task-specific commands:

- Workspace and settings: `load_workspace`, `update_settings`, `save_provider`, `add_idea`, `register_project`.
- Diagnostics and catalogs: `probe_provider`, `probe_mcp`, `list_runtimes`, `list_skill_catalog`.
- Sessions and tasks: `create_session`, `list_sessions`, `start_task`, `send_session_turn`, `cancel_task`.
- Verified work packets: `create_work_packet`, `get_work_packet`, `list_work_packets`, `start_work_packet`, `retry_work_packet`, `read_packet_artifact`.
- Project context and evidence: `list_project_files`, `read_project_file`, `get_session_changes`, `get_session_results`.

Normalized task updates use the `game-studio://task-event` Tauri event channel. There is no renderer-facing generic shell, arbitrary filesystem, generic HTTP, credential-dump, Unity-mutation, commit, push, publish, or installer command.

## Security boundaries

- Renderer operations stay behind the typed commands listed above; unknown request fields and invalid identifiers are rejected at the Rust boundary.
- Provider credentials are transient request fields. They are never part of the persisted workspace schema.
- Endpoints must use HTTPS or an explicit loopback IP over HTTP. URL userinfo, query strings, fragments, redirects, and off-machine plain HTTP are rejected.
- Loopback diagnostics bypass ambient proxy configuration. Responses are capped at 256 KiB and requests time out.
- Unity registration canonicalizes a local path, rejects network/UNC paths, and requires `Assets/` plus `ProjectSettings/ProjectVersion.txt`.
- MCP diagnostics use `initialize`, `notifications/initialized`, `tools/list`, and `resources/list`. For a selected project, the app may read only an explicitly advertised resource named `project_info` at `mcpforunity://project/info` or the legacy `unity://project/info` URI, and uses a successful response's `data.projectRoot` solely to verify canonical identity.

Workspace state is JSON under the current Windows user's Tauri app-data directory for identifier `studio.hoatv.gamestudio`. Writes are serialized through one backend mutex and replaced atomically. Corrupt state is preserved and returned to the UI as a typed error.

## Practical execution workflow

1. Register a local Unity project and configure an OpenAI-compatible provider in Settings. Credentials remain session-only.
2. In a new session, use **Prepare task** for a planning-only composer draft or **Prepare execution packet** for an editable bounded execution draft.
3. Complete the packet's project-relative allowed-file list and select a backend-owned acceptance check. The app will not create a packet with an empty file scope.
4. Create and run the packet. Every project write or process check still requires its own one-shot approval. Requests outside the declared files or check IDs fail closed.
5. Review Changes and Results in the context pane. A runtime completion message alone never verifies the packet; `Verified` requires a successful, fresh backend-observed check bound to the current attempt and input digest.
6. If an attempt fails or is interrupted, use **Retry as new attempt**. Preserved evidence remains visible, while changed input after a check is reported as stale instead of PASS.

Strict per-file packets currently execute only through the OpenAI-compatible provider broker. Codex CLI sessions remain available for ordinary tasks but are explicitly disabled for strict packets until that runtime can enforce the same file-level scope.

## Development prerequisites

- Windows 10 or 11 with WebView2 support.
- Node.js compatible with Vite 8 (Node 20.19+ or 22.12+), and npm.
- Stable Rust with the `x86_64-pc-windows-msvc` target.
- Microsoft C++ Build Tools and Windows SDK required by Tauri.
- Network access may be needed on the build machine for the first Rust/npm dependency restore and installer tooling.

Install exact npm versions from the lockfile:

```powershell
cd app
npm.cmd ci
```

## Commands

```powershell
cd app
npm.cmd test -- --run
npm.cmd run typecheck
npm.cmd run build
node check-i18n.cjs

cd ..
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --all-features -- -D warnings

cd app
npm.cmd run desktop
npm.cmd run package
src-tauri\tests\package_smoke.ps1
```

`desktop` starts the Vite server and a native development window. `package` produces the release executable at root `target/release/game-studio-desktop.exe` and installer artifacts below root `target/release/bundle/nsis/` and `target/release/bundle/msi/`; it does not install them. `build.bat` wraps the release package build and `run.bat` launches the root-workspace executable after building it when absent.

`package_smoke.ps1` is read-only: it never starts the executable or installs MSI/NSIS packages. It checks that the executable and both installer formats exist, are non-empty, are not older than relevant source inputs (or an explicit `-NotBeforeUtc` cutoff), and reports their sizes, SHA-256 hashes, and UTC timestamps. Provider, MCP, and runtime tests use disposable executables or loopback fixtures and must not contact configured or paid services.

To inspect explicitly named artifacts after a build, keep every path under the same release root:

```powershell
src-tauri\tests\package_smoke.ps1 `
  -ReleaseRoot (Resolve-Path ..\target\release) `
  -ExecutablePath (Resolve-Path ..\target\release\game-studio-desktop.exe) `
  -NsisPath (Resolve-Path ..\target\release\bundle\nsis\*.exe) `
  -MsiPath (Resolve-Path ..\target\release\bundle\msi\*.msi)
```

## Evidence limitations

- Provider model discovery and the optional tool-call probe are diagnostics, not authorization for project execution.
- UI cancellation invalidates an in-flight result and immediately restores controls; the bounded backend HTTP request may continue until its timeout.
- MCP project identity is accepted from `result._meta.projectPath` or `result.projectPath` during initialization, or from an advertised `project_info` resource at the current or legacy allowlisted URI. The `resources/read` content URI must match the request, and its text JSON must report `success: true` with a valid `data.projectRoot`; malformed or failed content leaves the selected project unbound and limited. Other resource names or URIs are never read for identity.
- Native GUI observation, Unity bridge compatibility, paid-provider behavior, and clean-machine installer acceptance require separately approved runtime evidence.
