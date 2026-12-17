# Recon: Orca daemon, native Rust, pairing/relay, T3Code, agent status

Sources (shallow clones, 2026-12-17): `scratchpad/orca` (stablyai/orca, MIT, "Copyright (c) 2026 Lovecast Inc."),
`scratchpad/t3code` (pingdotgg/t3code, MIT, code only — name/branding are trademarked, see `TRADEMARK.md`).
Paths below are relative to each repo root.

---

## 1. Orca daemon

### Process model

```
Electron main ──(spawns/adopts)──► terminal daemon (Node/Bun JS: src/main/daemon/daemon-entry.ts)
                                      │  owns: session ids, shell launch plan, headless VT emulator
                                      │  (@xterm/headless), scrollback snapshots, history log, agent relays
                                      └──► orca-terminal-host (Rust, native/orca-terminal-host)
                                             owns: PTY master fds / ConPTY handles, waitpid, job objects
Electron main ──► backend utilityProcess (src/main/backend*, backend-desktop/backend-supervisor.ts)
Electron main ──► optional relay daemon (src/main/daemon/daemon-relay-entry.ts, DaemonRelayServer)
standalone `orcad` (Bun) = same runtime headless for SSH/WSL/remote hosts
```

- `src/main/backend` + `backend-desktop` = Electron `utilityProcess` backend under a supervisor; `core-desktop` = app
  composition, quit fence (`desktop-core-quit-fence.ts`), shutdown, update-restart preservation (flush store, save agent auth).
- The daemon is a detached child (Linux: own systemd scope, `process-scopes/daemon-cgroup-scope.ts`; macOS packaged: a
  signed copy `Orca Agents.app` started as a non-persistent **launchd** job; Windows: daemon host relocated to
  `%LOCALAPPDATA%` so auto-update cannot delete it).
- The Rust PTY host runs either as a stdio child (`--pty-bridge`) or **detached server** (`--listen <sock> --token-file`),
  so PTY handles survive *JS daemon upgrades* (live handover, protocol v69).

### What survives app quit

| Thing | Survives quit? | Survives daemon upgrade? | Survives reboot? |
|---|---|---|---|
| Terminal PTYs (shells, TUI agents) | yes (daemon keeps running) | yes, via Rust host handover (`prepareHandover` → new daemon `hello{claimController,startBuffered}` → `resumeStream`, ≤4 MiB/PTY buffered, exit/inputClosed never dropped) | no — scrollback is **cold-restored** from the on-disk history log/checkpoint (`history/restoration/*`) |
| Chat/ACP agents ("provider relay", v63+) | yes — daemon owns the agent child, spools stdout | kept relays are re-attached | no |
| Tool relay front (bot chat tools, v65) | yes | — | no |
| App UI state | flushed to store on quit | — | yes |

Daemons stay up after the app quits; on idle they retire (`shutdownIfIdle`, Rust host idle reaper 15 s after last PTY exit;
stale packaged daemons from an older app version are recycled once drained — `resolveStaleDaemonRecycleVersion`).

### Endpoint / socket layout (`launch/daemon-spawner.ts`, `endpoint/publication/*`)

- Runtime dir: `<userData>/daemon/` (0700). Files per protocol version:
  `daemon-v<N>.sock`, `daemon-v<N>.token`, `daemon-v<N>.pid` (pid file carries pid, startedAtMs, launchNonce, bootId,
  Linux start ticks, appVersion, entryPath, cgroup unit…).
- **Socket name is versioned by protocol** so incompatible generations coexist (old daemon keeps serving its terminals).
- Unix path too long → fallback `/tmp/.orca-daemon-<uid>/<sha256(runtimeDir)[:12]>/` and both dirs are checked to be
  owned by uid and mode `&077 == 0` *before connecting* (a planted listener would receive the hello token).
- Windows: named pipe `\\?\pipe\orca-terminal-host-v<N>-<hash>`.
- Provider relay runtime: `<userData>/daemon/relay/`. Rust host: `pty-host-v1.sock` (0600, peer uid via
  `getpeereid`/`SO_PEERCRED`) or owner-only SID-DACL pipe `\\.\pipe\orca-pty-host-v1-<hash>`.
- Terminal history: `<userData>/terminal-history/` (private, permission repair scheduled).
- Publication protocol (`daemon-endpoint-ownership.ts`): bind private `.p<hex>` name → exclusive `link` → on EEXIST prove
  incumbent dead by connecting → re-check entry unchanged → probe again → `rename` → verify kept.

### Wire protocol (daemon ↔ app)

- Two sockets per client: **control** (request/response) and **stream** (events), plus `tool-relay` role.
  `HelloMessage {type:'hello', version, token, clientId, role, streamFraming?}` (`protocol/daemon-hello-protocol.ts`).
  Response returns `daemonIdentity` with **capability flags** (`providerRelay`, `providerRelayFlowControl`, …).
- Control framing: NDJSON. Request `{id, type, payload}`. Types (`protocol/daemon-rpc-contract.ts`): `createOrAttach`,
  `cancelCreateOrAttach`, `write`, `resize`, `pausePty`, `resumePty`, `signal`, `kill`, `detach`, `getSnapshot`,
  `getCwd`, `getSize`, `listSessions`, `clearScrollback`, `setSessionBackground`, `takePendingOutput`, `reportFocusLost`,
  `shutdown`, `shutdownIfIdle` + provider-relay (`relaySpawn`, `relayAttach`, `relayAck(s)`, `relayCredit`…), handover,
  health, foreground-process inspection.
- Stream framing: NDJSON by default; negotiated `binary-v1` (`transport/framing/daemon-stream-binary-framing.ts`):
  `[kind u8][len u32 BE][body]`; EVENT body = JSON; DATA body = `[metaLen u16][meta JSON][raw UTF-8 bytes]` — terminal
  bytes are never JSON-escaped. Frame cap = NDJSON line cap.
- Events (`protocol/daemon-stream-events.ts`): `data {data, seq}`, `exit {code, incarnationId, cause}`,
  `terminalError`, `dataGap {droppedChars}`, `transientFact` (bell, command-finished, pr-link, 2031 theme subscribe,
  foreground-changed), `inputClosed`, `sessionBackgroundMarker`, `retainedForChats`. Rule: older apps ignore unknown events.
- **Versioning**: single integer `PROTOCOL_VERSION = 74` (`protocol/daemon-protocol-version.ts`) with a changelog comment
  per bump, `PREVIOUS_DAEMON_PROTOCOL_VERSIONS = [1..73]`, and `supportsX(version)` gates. Provider relay capabilities
  are a frozen table by version (`PROVIDER_RELAY_CAPABILITIES_BY_PROTOCOL`, "a shipped row never changes").
  One feature shipped without a bump → `focusLossReportSupport` returns `'ask'` for v54 (scar).
- **Terminal output streaming**: Rust host `EVT_DATA [pty_id u32][fg_pgid i32][bytes]` → daemon feeds headless emulator
  (complete model always kept) + batches per session (`daemon-stream-data-batcher.ts`) → binary DATA frames with `seq`.
- **Backpressure** (`transport/stream/daemon-stream-backpressure.ts`): per-session high/low water 256 KiB/128 KiB;
  global 4 MiB/1 MiB, under global pressure per-session drops to 64/32 KiB. Over the mark the daemon **pauses the PTY
  reader** (Rust `pause`/`resume`) — the shell blocks, nothing is lost. A stalled consumer gets a 5 s failsafe →
  keep-tail dropping + `dataGap` event (only the monitoring stream loses bytes; the emulator stays complete).
  Provider relay uses byte-credit windows: initial 256 KiB, refill at 64 KiB, max in-flight 512 KiB (v68).
- **Replay/scrollback on reconnect**: `createOrAttach` returns `snapshot: TerminalSnapshot` = serialized ANSI of screen
  + scrollback + modes + cursor + cwd + title + `outputSequence` (`protocol/terminal-snapshot.ts`), built by the
  headless xterm (`emulation/headless-emulator.ts`, SerializeAddon). Client paints the snapshot then applies live
  `data` with `seq > outputSequence`. Cold restore (after reboot/crash): length-prefixed append log `OCKL` v1
  (`history/storage/terminal-history-log.ts`, frames OUTPUT/RESIZE/CLEAR, torn-append-safe) + periodic checkpoints,
  replayed through a fresh emulator. Agent relays: stdout lines spooled (memory cap, then file) with seq; app acks;
  reattach replays un-acked lines; unanswered requests (permission prompts) are re-presented
  (`provider-relay/provider-relay-spool*.ts`, `provider-relay-pending-requests.ts`). Detached agent cap: 24 h; an agent
  nobody attached within 60 s is killed (`provider-relay-detached-cap.ts`).

### Traps that already cost Orca → rules for Nyris

From `src/main/daemon/AGENTS.md` (endpoint ownership):
1. Only a daemon publishing itself may touch the canonical socket entry, and only to replace an entry it just proved dead. Nobody removes a name it didn't create.
2. "Can't tell" ≠ "dead": only *connection refused / missing* prove death; timeout or EPERM must decline.
3. Publish with exclusive `link` first, never an unconditional `rename`.
4. Swap with `rename`, never `unlink`+`link` (leaves a gap on every observation).
5. Never identify a socket entry by birthtime/ctime; ask "is something serving?".
6. No sweeper for other processes' leftovers; each actor deletes only its own scratch names.
7. Scratch-name patterns must never collide with what any released build sweeps.
8. Never remove the endpoint on shutdown — leave a dead entry; next publisher replaces it atomically.
9. A daemon never creates a session on an endpoint it no longer holds; it drains.
   (Root bug: Node `server.close()` unlinks the path unconditionally → deleted a live replacement's socket → "terminals accept keys and never run them". In Rust, never use a std/tokio helper that unlinks on drop.)

From the rest of the code/docs:
10. Version the socket/pipe name, token file and pid file by protocol version; old daemons keep their own endpoint.
11. Fallback socket dirs in `/tmp` must be verified owner=uid and mode 0700 before *connecting* (token theft).
12. Authenticate every connection (token file 0600, constant-time compare, peer-uid check on Unix, owner-only DACL on Windows).
13. Every wire behaviour change = protocol bump or capability flag. Never ship silently (v55 scar). Capability rows, once shipped, are frozen.
14. Clients must ignore unknown events/fields; servers must reject unknown requests explicitly so clients can feature-detect.
15. Keep terminal bytes binary on the wire (no JSON escaping); keep surrogate/UTF-8 split safety at frame boundaries.
16. Backpressure by pausing the PTY reader per session, not by dropping; drop only the monitoring copy, emit an explicit gap event, keep the emulator complete.
17. The process holding PTY fds must be tiny and rarely change; everything that evolves lives elsewhere (Orca split Rust host vs JS daemon so upgrades don't kill shells).
18. Fence spawns server-side (`cancelAfterMs`) so a client timeout never leaves an orphan PTY published.
19. Every attach gets an incarnation id; a respawn under the same session id starts clean.
20. Persist scrollback as an append log with length-prefixed frames + checkpoints; recovery stops at a torn tail.
21. macOS: a daemon forked from the app charges TCC (privacy) grants to the app path; when an update replaces that path the daemon is denied permanently. Run the daemon from a stable signed copy (launchd job) and keep the same bundle id/team. NB: an ad hoc–signed build's designated requirement is a cdhash, so every update = new TCC identity — relevant since Nyris won't pay for Developer ID (decide early).
22. Windows: run the daemon from a copy under `%LOCALAPPDATA%` (auto-update deletes the install dir); create per-PTY Job Objects without `BREAKAWAY_OK` (MSYS children escape); start children suspended → assign job → resume; avoid `PSEUDOCONSOLE_INHERIT_CURSOR` (hangs) and DLL search-order hijacks (`LoadLibraryExW` with `SEARCH_DLL_LOAD_DIR|SYSTEM32`); never fork `powershell.exe` for process tables; avoid EDR-scored patterns (`-EncodedCommand`, `cmd /c` with free text).
23. Unix spawn: no heap allocation between `fork` and `exec` (portable-pty's fd-dir walk deadlocks musl's allocator) — Orca wrote its own async-signal-safe spawner (`unix_pty.rs`).
24. Bound PTY write queues (16 MiB) on a dedicated writer thread with O_NONBLOCK masters, so XOFF/SIGSTOP'd children can't wedge the host; emit `inputClosed`.
25. Linux: ship against a glibc floor (Orca: 2.31 / Ubuntu 20.04); fail packaging if a binary needs newer symbols.
26. A single fan-out point for PTY output: every consumer (UI, phone, CLI, tail buffer) subscribes to the same stream (mobile bug: daemon PTYs never fed `runtime.onPtyData`, phone saw no output — `mobile/terminal-output-streaming-findings.md`).
27. Mobile reconnect: no "give up after N attempts"; reconnect on foreground/AppState and network change; detect half-open sockets fast after resume; screens must always read the *current* client (`mobile/issue-5049-unresponsive-session-findings.md`).
28. (T3) One transport retry owner per environment; probe an existing socket before replacing it; reconnection never auto-replays mutations.
29. (T3) Never kill a process found by name/path match; only PIDs captured at spawn. Stop a remote server only if you launched it.

---

## 2. Native Rust in Orca

### `native/orca-terminal-host` (~7.7k LOC Rust, v0.2.0, `[[bin]]` only, no `lib.rs`)
- Deps: `serde`, `serde_json`, `libc` (unix). No tokio, no portable-pty (replaced), no VT crate.
- Files: `main.rs` (command loop, `CommandOp`), `wire.rs` (framing), `pty_session.rs` (spawn/read/write/exit),
  `server.rs` (detached listener, auth, controller claim, handover buffer), `unix_pty.rs` (async-signal-safe fork/exec,
  IUTF8, logical PWD), `windows_conpty.rs` (direct ConPTY, bundled `conpty.dll`/`OpenConsole.exe` fallback, Job Objects),
  `process_inspect.rs` (foreground pgid/process name, macOS libproc).
- Wire `pty-bridge-v1`: `[u32 BE len][u8 kind][payload]`, ≤16 MiB. Kinds: `0x01 CMD_JSON {id, op}`, `0x02 CMD_WRITE
  [pty_id][bytes]`, `0x03 CMD_FENCED_WRITE [pty_id][expected_fg_pgid][bytes]`, `0x81 EVT_JSON`, `0x82 EVT_DATA
  [pty_id][fg_pgid][bytes]`.
- Talks to Node via stdio (bridge mode) or a 0600 Unix socket / DACL'd pipe with bearer token (detached mode). Node
  side: `src/main/pty/rust-pty-host/rust-pty-wire.ts`, `pty-backend.ts`.
- Ownership contract (README): no VT emulation, no domain concepts, no SCM_RIGHTS fd passing; CI test forbids
  `alacritty_terminal` in it.
- Licence: repo root MIT (Lovecast Inc.); **no per-file headers**, `publish = false`.

### `native/orca-sidecar` (~7.9k LOC Rust) — the file watcher
- Deps: `notify = 8` (macOS FSEvents, Windows ReadDirectoryChangesW), direct `inotify 0.11` on Linux (poll + eventfd),
  `regex`, `serde(_json)`, `libc`.
- `orca-sidecar watch`: NDJSON over stdin/stdout. 50 ms coalescing with non-starving flush deadlines, bounded queues →
  `overflow` signal, path-only filtering (no `stat` into ignored or TCC-protected trees), shallow `.git` mode with an
  include allowlist (`HEAD`, `index`, `logs/HEAD`, `refs/heads/*`) that is race-safe on mkdir, delivery-health canary
  (`healthy|stalled|unknown`).
- Other crates: `windows-agent-hook` (std-only `.exe` that posts hook events), `windows-cli-launcher`.

### Reuse verdict
- Not consumable as crates (bin-only, unpublished). **Vendor modules** into Nyris crates, keeping the MIT notice
  ("Copyright (c) 2026 Lovecast Inc.") in a `THIRD_PARTY`/header.
- Take as-is or nearly: `unix_pty.rs`, `windows_conpty.rs`, `process_inspect.rs` (hard-won platform code), `wire.rs`
  framing idea, the handover state machine in `server.rs` (if Nyris keeps a separate PTY holder). From the sidecar:
  `linux_inotify.rs`, `filter.rs`, `macos_*` caches, `canary.rs`, the coalescer in `watcher.rs` — turn them into a
  library called in-process by the daemon instead of a stdio sidecar.
- Do not take: the JSON-over-stdio boundary (Nyris daemon is Rust, call in-process), the Node-side orchestration.
- Nyris still needs a VT emulator in the daemon for snapshots and phone replay (Orca uses `@xterm/headless`). Candidate:
  `alacritty_terminal` (shared with GPUI rendering, as Zed does) — **verify** serialization-to-ANSI support; Orca
  relies on xterm's SerializeAddon, which alacritty does not provide out of the box.
- **Architecture decision this forces**: if `nyris-daemon` owns PTYs in-process, every daemon upgrade kills every shell.
  Options: (a) keep a minimal `nyris-pty-host` (Orca's split: PTY fds + handover only, almost never changes), or
  (b) accept terminal restart on upgrade, with cold-restored scrollback from the append log. (a) is the Orca answer and
  the vendored code already supports it.

---

## 3. Mobile pairing and relay

### Pairing flow
- `orca pair` / UI calls `pairing.createOffer {scope: 'mobile'|'runtime', address?, relay?, rotate?}`
  (`src/shared/remote-runtime/pairing/pairing-create-offer-contract.ts`). Result: `pairingUrl`, QR text, endpoint,
  deviceId, connectionMode.
- QR = `orca://pair?code=<base64url(JSON)>` (query, not fragment, because Android camera intents drop fragments —
  `pairing/pairing.ts`). Offer v2 (`pairing/mobile-relay-pairing-offer.ts`): `endpoint` (ws://LAN-or-Tailscale:6768),
  `deviceToken`, `publicKeyB64` (desktop Curve25519 key, **pinned at pairing**), `pairedDeviceId`, `scope`,
  `hostDescriptor`, optional `relay {directorUrl, cellUrl, assignmentEpoch, relayHostId, inviteToken, e2eeFraming: 2,
  inviteExpiresAt ≤ 10 min}`.
- Address auto-selection (`pairing-address-auto-selection.ts`): real LAN adapter first; Tailscale (100.64/10 on
  `tailscale*`/`utun*`) reachable across networks; Docker/Hyper-V/VM bridges excluded; tunnels last.
- Default WS port `6768` (`runtime/rpc/server/runtime-rpc-pairing-types.ts`).

### Device identity and keys
- Bearer `deviceToken` from the offer, then upgrade to a **per-device Ed25519 key** (`pairing.registerDeviceKey`,
  capability `pairing.device-key.v1`). Proofs sign `orca-device-proof/v1\0<purpose>\0<transcriptHash>` with purpose
  `auth|redeem|register|share-send` — one proof per connection and purpose (`pairing/device-key-proof.ts`).
- Unpaired auth attempts are throttled (`runtime/rpc/mobile/unpaired-device-auth-throttle.ts`); devices listed/revoked.

### End-to-end encryption (`src/shared/remote-runtime/e2ee/*`)
- Phone sends `e2ee_hello {clientPublicKeyB64 (ephemeral X25519), clientNonce, capabilities, context{transport:
  direct|relay, relayHostId}}`; desktop answers `e2ee_ready {desktopPublicKeyB64, nonces, cipher}`.
- Keys: X25519 shared secret → HKDF-SHA256(salt = sha256("orca-mobile-e2ee/v2/salt\0"‖nonces), info = label‖sha256
  (transcript)) → 96 bytes = m→d key, d→m key, sessionId. Cipher XSalsa20-Poly1305 or AES-256-GCM. Desktop key pinned
  from QR ⇒ the relay can't MITM. Same E2EE on direct LAN and relay.

### LAN vs relay choice
- Desktop setting `automatic` vs `local-only`; relay requires a signed-in Orca account (relay JWTs from Orca auth,
  ES256 JWKS — `cloud/apps/relay/src/authentication/relay-token-verifier.ts`).
- Phone (`mobile/src/transport/connection/mobile-endpoint-supervisor.ts`, `mobile-endpoint-hysteresis.ts`) dials both,
  prefers direct; leaves a live relay only after 3 faster direct probes over ≥10 s (2 probes / 3 s on joining a new
  Wi-Fi), 60 s dwell after falling back, cooldowns.

### Relay (`cloud/apps/relay`, `cloud/packages/relay-contract`)
- Both peers dial **outbound** WebSockets to a relay *cell*; the relay splices frames; a *director* assigns hosts to cells
  (regions, migrations, epochs). Host authenticates with an Orca JWT plus an X25519 challenge/HMAC proof
  (`host-proof-transcript.ts`). Postgres in prod, SQLite for tests. Separate push gateway (`cloud/apps/push`) holds
  APNs/FCM keys; host registers phones' push tokens.
- All of it presumes Orca's hosted account system and GCP. Not reusable as-is for a no-backend project.

### What the phone can do
- Runtime RPC = ~1,300 methods total (`src/main/runtime/rpc/methods/**`, biggest namespaces bots 204, browser 134,
  agentSession 105, orchestration 85, git 56, terminal 50, files 43, worktree 29).
- Phone allowlist = the routing table `runtime-rpc-mobile-method-routing.ts` (~271 methods: files, terminals,
  worktrees, agent sessions, git/source control, projects, accounts, notifications…). Each routed as
  `execution-host | paired-desktop | default-scope-host`.
- Wire frames: JSON `{id, deviceToken, method, params}`; terminals via `terminal.subscribe` (initial `scrollback`
  then `data`), `terminal.send`, `terminal.read`. Contract goldens: `mobile/rpc-foundation/goldens/*.json`
  (118 recorded scenarios, format v6) — a good model for Nyris's Kotlin/Swift contract tests.

### What Nyris must self-host or replace
- Replace Orca account + JWT relay auth: the relay authenticates nothing but "this host key's invite"; trust comes from
  E2EE pinned at QR time.
- Replace director/cells/regions: one small splice relay (single binary, self-hostable, or none at all with Tailscale).
- Replace the APNs/FCM push gateway: ntfy (self-hosted or ntfy.sh) for both platforms; on iOS (AltStore, no APNs)
  ntfy's iOS app or polling only.

---

## 4. T3Code

- **Architecture** (`docs/internals/01_architecture.md`): server owns providers, terminals, git, checkpoints, durable
  state; clients (web/desktop/RN mobile/Nitro mobile) share `packages/client-runtime` for connection + domain state;
  `packages/contracts` = typed wire boundary (Effect Schema + Effect RPC over WebSocket, JSON serialization:
  `RpcSerialization.layerJson` in `apps/server/src/ws.ts`, `packages/client-runtime/src/rpc/session.ts`).
- **Per-method access checks**: scopes such as `orchestration:read|operate`, `terminal:read|operate`,
  `filesystem:read|write`, `settings:write`, `providers:manage`, `access:read|write`, `relay:*`
  (`packages/contracts/src/auth.ts`). `RPC_REQUIRED_SCOPES … satisfies Readonly<Record<WsRpcMethod,
  AuthEnvironmentScope>>` (`apps/server/src/auth/RpcAuthorization.ts`) → **adding a method without a scope fails to
  compile**. Socket authentication grants nothing by itself. Delegation only narrows; credential-returning routes need
  `access:write` plus every scope handed out.
- **Pairing links**: one-time bootstrap credential (default TTL 5 min, `PairingGrantStore.ts`), in the **URL fragment**
  (`#token=`) so it never reaches a hosted origin or logs (`packages/shared/src/remote.ts`), wrapped as
  `t3code://pair?…` for desktop/mobile scan. Exchanged for a scoped session; sessions can be DPoP-bound (ES256 proof
  key; invalid proof fails, no fallback to bearer). Long-lived tokens never go in socket URLs: clients mint short-lived
  WS tickets over HTTP.
- **Event sourcing + checkpoints**: `Orchestrator` decides events from commands with no I/O; `EventSink` commits
  events + projections + command receipts (idempotency) + outbox effects in one SQLite transaction; `EffectWorker` runs
  side effects after commit in per-kind lanes and feeds results back as commands. Bounded replay window; clients resume
  streams with `afterSequence`, server answers `snapshot-required` on a gap (`contracts/src/orchestrationV2.ts`).
  Turn completed ≠ follow-up settled. Checkpoints = hidden git refs (`refs/t3/checkpoints/<b64 threadId>/turn/<n>`,
  `apps/server/src/storageCleanup.ts`), never commits on the user's branch;
  revert is refused if the provider can't roll back its conversation.
- **Multi-machine**: each server is an *environment* with a stable ID independent of route (LAN, Tailscale, SSH,
  T3 Connect tunnel). Routes are untrusted hints; verify identity before sending credentials; never downgrade
  HTTPS→HTTP; never fall back to loopback. Descriptor carries `alwaysOn` (laptops are often offline) and capability
  flags; single `ORCHESTRATION_PROTOCOL_VERSION` + capabilities rather than lockstep versions
  (`packages/client-runtime/src/connection/compatibility.ts`). T3 Connect = Clerk + Cloudflare tunnels; the relay is a
  broker that mints DPoP-bound bootstrap creds and is **not in the data path**.
- Updates (`07_server-updates.md`): stable launcher owns the service; new runtime starts as a trial, migrations + gates,
  launcher commits; DB snapshot before update, rollback on failure.
- Mobile: `apps/mobile-nitro` reuses `client-runtime` unchanged; only platform layers (keychain, P-256 DPoP keys, push,
  files) are native — the same split Nyris wants with a shared Rust core.

### Better than Orca
1. Exhaustive compile-time method→scope map vs Orca's allowlist routing table (271 phone methods).
2. One protocol version + capability flags vs 74 integer bumps with per-version gates.
3. Durable intent via event log + outbox + command receipts vs ad hoc per-feature persistence.
4. Pairing secret in fragment, 5-min one-time, DPoP-bound sessions, WS tickets.
5. Stable environment identity, route-agnostic; `alwaysOn` for laptops.
6. Checkpoints as hidden refs.
7. Clear written traps (one retry owner, no pattern kill, no auto-replay of mutations).
Orca is better on: terminal persistence (daemon + Rust host + handover + cold restore), binary terminal framing and
backpressure, E2EE that doesn't trust any relay, LAN/relay hysteresis.

---

## 5. Agent status detection (Orca)

`src/main/agent-hooks/README.md`, `src/main/<agent>/hooks/*`, `src/shared/agent-status/*`, `src/shared/program-status/*`.

1. Orca installs managed hooks into each agent CLI's own config (e.g. `~/.claude/settings.json` events SessionStart,
   UserPromptSubmit, PreToolUse, PostToolUse(Failure), PermissionRequest, Stop/StopFailure, Subagent*, PostCompact,
   SessionEnd — `src/main/claude/hooks/claude-managed-hook-events.ts`; plugins for OpenCode/Amp/pi).
2. Every PTY gets env vars `ORCA_PANE_KEY`, `ORCA_TAB_ID`, `ORCA_WORKTREE_ID`, `ORCA_AGENT_LAUNCH_TOKEN`,
   `ORCA_AGENT_HOOK_ENDPOINT` (a file holding port/token of a loopback HTTP server on a random port), so the hook script
   (`curl` POST, token kept in a 0600 curl config, not argv) knows which pane it belongs to; if the server is down it
   writes to a spool dir that is replayed later.
3. The hook server normalizes events to `working | blocked | waiting | done` (+ prompt, tool, reply, session id, model,
   subagents) per pane (`AGENT_STATUS_STATES`, `shared/agent-status/contracts/agent-status-types.ts`).
4. Fallback: OSC 7501 "Program Status Protocol" parsed from PTY output (Orca answers the `?` probe); hooks win, OSC fills
   gaps or takes over after 2 min of hook silence; window-title glyph trackers as last resort.
5. Claude's PreToolUse can block up to 8 s waiting on Orca's decision (deny/updatedInput); everything else is observe-only.
