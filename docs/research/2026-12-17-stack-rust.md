# Nyris: Rust stack recon (verified 2026-12-17)

Sources: crates.io API, npm registry, GitHub API (repo metadata, README, Cargo.toml, docs). No builds run.
"NOASSERTION" on GitHub just means GitHub could not classify the licence. Each one was resolved below from the LICENSE file or crates.io metadata.

## Summary table

| Component | Choice | Version | Licence | Last release | Verdict |
|---|---|---|---|---|---|
| UI framework | `gpui` + `gpui_platform` (crates.io) | 0.3.0 | Apache-2.0 | 2026-12-09 | Use it, pinned with `=`. Pre-1.0, so expect breaking changes |
| Components | `gpui-kit` (meta crate) / `gpui-component` | 1.0.0 | Apache-2.0 (docs prose also CC BY 4.0) | 2026-12-14 | Use it, but our GPUI version must be theirs (`=0.3.0`) |
| Tokio bridge | vendor Zed `crates/gpui_tokio` | unpublished, about 80 lines | Apache-2.0 | n/a | Vendor it with the NOTICE |
| VT emulator (desktop + daemon) | `alacritty_terminal` | 0.26.0 | Apache-2.0 | 2026-04-06 | Use it. Expect to fork, as Zed and ELYTerminal do |
| VT alternative | `libghostty-vt` (Uzaaft/libghostty-rs) | 0.2.2 | MIT OR Apache-2.0 (Ghostty is MIT) | 2026-09-28 | Watch it. Young, needs Zig 0.17 or a prebuilt lib, but has a C ABI usable from Swift and Kotlin |
| PTY | `portable-pty` (wezterm) | 0.9.0 | MIT | 2025-02-11 (22 months old) | Fallback only. `alacritty_terminal::tty` already has unix + ConPTY |
| Agent protocol | `agent-client-protocol` | 5.9.0 | Apache-2.0 | 2026-12-11 | Use it as the main agent integration |
| Claude adapter | `@agentclientprotocol/claude-agent-acp` (npm) | 0.118.1 | Apache-2.0, **depends on proprietary SDK** | 2026-12-16 | Spawn at runtime, never bundle |
| Codex adapter | `@agentclientprotocol/codex-acp` (npm) | 2.16.1 | Apache-2.0 | 2026-12-16 | Use it (`zed-industries/codex-acp` is archived) |
| Git (read) | `gix` | 0.91.0 | MIT OR Apache-2.0 | 2026-11-22 | Use for graph, status, diff, worktree list/add |
| Git (write) | `git` CLI | system | GPL-2.0 (separate process) | n/a | Use for rebase, cherry-pick, stash, checkout, reset, push, worktree remove |
| Git alternative | `git2` (libgit2 1.9.8) | 0.21.0 | crate MIT/Apache, libgit2 GPL-2.0 + linking exception | 2026-12-05 | Not needed. Legal in an MIT app if we ever want it |
| Local IPC | `interprocess` (tokio feature) | 2.4.11 | 0BSD OR Apache-2.0 | 2026-11-30 | Use it (Unix sockets + Windows named pipes) |
| Protocol schema | protobuf: `prost` / Wire (Kotlin) / swift-protobuf | 0.14.6 / 7.2.2 stable (8.0.0-alpha04 out) / 1.44.0 | Apache-2.0 (all three) | 2026-11 / Maven updated 2026-12-16 / 2026-12-16 | **Recommended** |
| Protocol alternative | JSON-RPC + `schemars` + quicktype | 1.2.3 / v26.0.0 | MIT / Apache-2.0 | 2026-10 / 2026-07 | Runner-up |
| Persistence | `rusqlite` (feature `bundled`) | 0.44.0 | MIT (SQLite is public domain) | 2026-12-10 | Use it |
| Async runtime | `tokio` | 1.54.2 | MIT | 2026-12-11 | Use it in the daemon; bridged in the app |
| Relay crypto | `rustls` + `tokio-rustls`, pinned keys, QR pairing | 0.23.49 / 0.26.6 | Apache-2.0 OR ISC OR MIT | 2026-12-11 | Use it. Platform TLS works on Android and iOS |
| Relay alternative | `snow` (Noise) | 0.10.3 | Apache-2.0 OR MIT | 2026-12-01 | Avoid. The Kotlin and Swift Noise libraries are tiny or stale |

**No GPL, AGPL or LGPL in the recommended set.** The only GPL items are reading references we must never copy or link: Zed's `terminal`, `editor` and other crates (GPL-3.0-or-later), and libgit2 (GPL-2.0 + linking exception, only if `git2` is used). Several GPUI terminal apps found on GitHub are also GPL-3.0 (shell-rs, ThinkTerm, ashell). Do not copy from them.

---

## 1. GPUI

- **Where it lives.** GPUI has its own repo, `zed-industries/gpui`, and is **published on crates.io**: `gpui 0.3.0` (2026-12-09). Previous releases were 0.2.2 (2025-10-22) and 0.2.0 (2025-10-09). The repo is Apache-2.0 (LICENSE-APACHE only, hence GitHub's NOASSERTION). Bundled fonts and example artwork carry their own licences.
- **How releases work.** The publishing workflow creates tags (`v0.3.0`), not GitHub releases. The `shaders-metal-*` and `shaders-d3d11-*` tags are build artefacts.
- **How to depend on it** (from the README):
  ```sh
  cargo add gpui gpui_platform --features gpui_platform/font-kit,gpui_platform/wayland,gpui_platform/x11
  ```
  - `gpui` provides the types and `gpui_platform` the OS backend. Upgrade them together and pin both with `=`, because the API is pre-1.0 and breaks.
  - The README also lists optional `[patch.crates-io]` forks. The Linux ones (`calloop`, `khronos-egl`) are worth copying into the root `Cargo.toml`.
- **Repo layout.** The crates are `gpui`, `gpui_macros`, `gpui_platform{,_apple,_ios,_linux,_macos,_web,_windows}`, `gpui_renderer_{metal,d3d11,wgpu}`, `gpui_scheduler`, `sum_tree`, `refineable` and so on.
- **Supported platforms.** macOS, Windows, Linux and FreeBSD, plus the web via wasm. **iOS is experimental** (`gpui_platform_ios` exists). Mobile apps stay native, so this doesn't matter for Nyris.
  - **macOS** renders with Metal. It needs full Xcode, not only the CLT: run `xcode-select --switch` and `xcodebuild -license accept`, then check `xcrun metal` and `metallib`. Shaders target macOS 12. Enable the `font-kit` feature or no text appears. The `runtime_shaders` feature compiles shaders at startup instead of at build time.
  - **Linux and FreeBSD** render with wgpu over Vulkan or OpenGL, through the `wayland` and/or `x11` features (neither is on by default).
    - Debian/Ubuntu packages: `build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1`. The docs also give Fedora and Arch lists.
    - When both features are on, GPUI picks Wayland if `WAYLAND_DISPLAY` is set and does not fall back to X11.
    - Native file dialogs need `xdg-desktop-portal`.
  - **Windows** renders with **Direct3D 11, not wgpu**, using DirectWrite for text. It needs the MSVC "Desktop development with C++" workload and a Windows 10/11 SDK. Release builds use `fxc.exe` to compile shaders. The GNU toolchain is not covered.
- **Toolchain.** There is **no MSRV**: GPUI tracks the latest stable, and its repo pins `rust-toolchain.toml` to `1.100.0`. Other crates in our stack need gix 1.95, sqlx 1.94 and libghostty-vt 1.96. Pin Nyris to the current stable in `rust-toolchain.toml`.
- **Accessibility.** Yes, through **AccessKit**. Elements take `.id()`, `.role(Role::Button)` and `.aria_label()`, and Tab focus works. There is an `a11y` example and a docs page (`docs/src/app/accessibility.md`). gpui-kit builds on this as well.
- **Getting started.** The `create-gpui-app` crate is at 0.1.5 (2025-03-17, repo last pushed 2025-04). It predates the `gpui_platform` split, so **don't use it**. The `cargo add` line above plus the quick-start `main.rs` at gpui.rs/docs is the template. gpui-kit also ships an "executable application recipe" (`examples/ai_recipes`).
- **Actions and keybindings** are part of the GPUI core (`docs/src/concepts/actions.md`): `#[derive(Action)]`, a keymap and key contexts. Use them to build user-editable keybinds.
- **Verdict:** use `gpui =0.3.0` from crates.io. The real constraint is choosing it in lock-step with gpui-kit.

## 2. gpui-kit / gpui-component (longbridge)

- **Repo and licence.** The repo `longbridge/gpui-kit` has 23k stars and is very active. Code is Apache-2.0. Documentation prose is additionally offered under CC BY 4.0 (`LICENSE-DOCS.md`), which is why GitHub reports NOASSERTION.
- **Releases.** v1.0.0 came out on 2026-12-14, after weekly releases (0.9.1 to 0.13.0 during November and December 2026).
- **Crates.**
  - `gpui-kit` is the single meta-dependency that re-exports GPUI.
  - `gpui-base` holds unstyled behaviour (comparable to Base UI).
  - `gpui-component` is the styled layer (comparable to shadcn).
  - Optional: `gpui-kit-assets` (icons), `gpui-webview` and `gpui-shell` (a JavaScript extension runtime).
- **GPUI pin.** The workspace pins `gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"` and `gpui_platform_apple = "=0.3.0"`.
  - The default feature is confusingly named `gpui-pre`, but it maps to `dep:gpui`, which is **official standalone GPUI 0.3.0**.
  - The macros come from `gpui-pre-macros =0.3.16`, a snapshot published by longbridge's maintainer so the macros resolve `::gpui_kit::`. Their expansion matches gpui-macros 0.3.0.
  - An alternative backend, `gpui-fast`, is longbridge's own fork. Avoid it.
  - Default features: `gpui-pre`, `component`, `assets`, `x11` and `web-threads`. `web-threads` only matters for wasm. Set `default-features = false` and choose features deliberately: `gpui-pre`, `component`, `assets`, `x11`.
- **Can we use our own GPUI version?** Not independently. Only one `gpui` can be in the dependency graph, and their pin is exact (`=`). Nyris has to use **whatever GPUI gpui-kit pins** (0.3.0 today) and upgrade when they do. Overriding with `[patch.crates-io]` to a git revision is possible but unsupported.
- **Feature checklist** (from the README and the `crates/component/src` modules):

| Need | Present? | Where |
|---|---|---|
| Dock layout with draggable tabs, nested splits, edge docks, serialisable | Yes | `dock/` |
| Theming: light/dark plus custom themes | Yes | `theme/`, 21 bundled themes in `themes/`, `.theme-schema.json` (JSON themes) |
| Keybinding/action system | Yes (GPUI core) | Kit adds `kbd.rs` for rendering shortcuts and `base/actions.rs`. A user-editable keymap UI is ours to build |
| Command palette | Yes | `command/` (command.rs, item.rs, state.rs) |
| Virtualised list/table | Yes | `virtual_list.rs` (variable heights), `table/` (virtual scrolling over "hundreds of thousands of rows", fixed and resizable columns). Good basis for a 100k-commit graph, with our own lane-drawing element per row |
| Text input / code editor | Yes | `input/`. The code editor handles about 200k lines with Tree-sitter highlighting and LSP diagnostics, completion and hover (ropey, syntect) |
| Tree view | Yes | `tree.rs` |
| Diff view | Yes | `diff/`, useful for git |
| Sidebar, tabs, title bar, status bar, menus, notifications, Markdown | Yes | `sidebar/`, `tab/`, `title_bar.rs`, `status_bar.rs`, `menu/`, `notification.rs`, `text/` |
| Terminal | **No** | We build it on alacritty_terminal |
| Accessibility and UI tests | Yes | AccessKit plus a headless UI test harness, and a `driver` feature to script real windows |

- **Verdict:** adopt it. It covers about 80% of the chrome Nyris needs (dock, tabs, sidebar, command palette, tree, editor, diff, virtual table, themes). We build the terminal element and the git-graph lane renderer ourselves.

## 3. Terminal emulation and PTY

- **`alacritty_terminal`**
  - 0.26.0 (2026-04-06, Apache-2.0, MSRV 1.85). Previous release 0.25.1 (2025-10).
  - Upstream is very active: commits up to 2026-12-10, including VT fixes like `CSI 1 J`.
  - It provides the full VT state machine (`vte`, also Apache-2.0), the grid, scrollback, selection, search, damage tracking, **and** `tty` with `unix` and `windows/conpty.rs`. So PTY spawning, ConPTY included, comes built in.
- **How GPUI apps render it.** A custom GPUI `Element`:
  - Lock the `Term`.
  - Walk `renderable_content()` cells.
  - Batch runs of cells sharing a style into `ShapedLine`s.
  - Paint background quads, then text, cursor and selection.
  - Map GPUI key and mouse events to escape sequences.
  - Zed's `terminal` and `terminal_view` crates do exactly this, but they are **GPL-3.0-or-later**: read them, never copy them.
  - Permissive references to read instead: `ELY-Open-Source/ELYTerminal` (MIT, gpui =0.3.0 + alacritty_terminal =0.26.0) and `sheprd-labs/sheprd` (Apache-2.0, a native GPUI client for a terminal multiplexer).
  - Note that Zed pins a **git fork** of alacritty (`zed-industries/alacritty@4c12966`), and ELY forks both alacritty and vte. Expect to carry a small fork as well.
- **Alternatives**
  - `libghostty-vt` 0.2.2: Rust bindings (MIT OR Apache-2.0) to Ghostty's VT library (MIT), MSRV 1.96.
    - It links an installed libghostty-vt found through pkg-config, or builds a vendored copy with **Zig 0.17**.
    - Its strength is a **C ABI**, so the same emulator could run in the daemon, the desktop app and both native mobile apps.
    - It is young (0.x, 429 stars). Revisit it in 2027.
  - `vt100` 0.18.1 (MIT, 2026-10-19): a simple screen model, good for **headless snapshots**, weak for a full interactive terminal.
  - `wezterm-term` (MIT): **git-only**, not on crates.io, and coupled to the wezterm workspace. Skip it.
- **PTY**
  - `portable-pty` 0.9.0 (MIT, from wezterm): Unix plus ConPTY. **Its last crates.io release was 2025-02-11, 22 months ago**, although the wezterm repo itself is active.
  - `pty-process` 0.5.4 (MIT, 2026-10): Unix only.
  - Since `alacritty_terminal::tty` already handles Unix and ConPTY, the daemon can use it directly. Keep `portable-pty` as a fallback.
- **Design consequence for the daemon/relay split**
  - The daemon owns the PTY **and** a headless emulator (alacritty_terminal, or vt100 if snapshots are all we need), so late joiners such as a phone or a restarted UI get a snapshot first, then the raw byte stream.
  - Each client runs its own emulator: alacritty_terminal on desktop; on Android, Termux's `terminal-emulator` and `terminal-view` libraries. These contain Apache-2.0 code derived from jackpal's emulator, but termux-app is GPLv3, so check the per-file headers before reusing them; on iOS, **SwiftTerm** (MIT, active).

## 4. Agents

- **`agent-client-protocol`** 5.9.0 (2026-12-11, Apache-2.0, MSRV 1.88).
  - Repo `agentclientprotocol/rust-sdk`, authored by Zed (`authors = ["Zed <hi@zed.dev>"]`).
  - Releases ship several times a week (5.5 to 5.9 between November and December 2026). Zed pins `=5.9.0` with the features `schemars`, `unstable` and `unstable_protocol_v2`.
  - The TypeScript SDK `@agentclientprotocol/sdk` is at 2.15.0.
- **Adapters**
  - Claude: **`@agentclientprotocol/claude-agent-acp`** 0.118.1 (Apache-2.0, 2026-12-16). It was renamed from the deprecated `@zed-industries/claude-code-acp`. It wraps **`@anthropic-ai/claude-agent-sdk`** 0.3.351, whose licence reads "SEE LICENSE IN README.md": © Anthropic, **Anthropic Commercial Terms, proprietary**. Claude Code itself (2.1.351) is under the same terms.
    → **Never bundle** the adapter, the SDK or Claude Code in Nyris. Spawn whatever the user has installed (or `npx`) at runtime.
  - Codex: **`@agentclientprotocol/codex-acp`** 2.16.1 (Apache-2.0, TypeScript, 2026-12-16). `zed-industries/codex-acp` is **archived**, and its npm package is deprecated in favour of this one. The new adapter is built on the **Codex App Server**.
- **Talking to agents directly instead**
  - **Codex `app-server`**: openai/codex is Apache-2.0, and `@openai/codex` is at 0.178.0. It speaks JSON-RPC over stdio, in-process or WebSocket, and has a rich API with approvals, fs and threads. Several parts are flagged experimental.
  - **Claude Agent SDK**: the TypeScript SDK is proprietary. The Python SDK (`anthropics/claude-agent-sdk-python`) is MIT but wraps the proprietary CLI.
  - Recommendation: use **ACP as the single agent abstraction**, so adding Gemini, opencode or others costs nothing. Add a direct Codex app-server driver later only if ACP lacks something (for example usage limits or thread history). Claude goes through ACP or plain `claude` in a PTY for terminal mode.
  - Usage-limit display, a feature the user relies on in Orca, may need provider-specific calls outside ACP. Check how Orca does it.

## 5. Git

- **`gix`** 0.91.0 (MIT OR Apache-2.0, 2026-11-22, MSRV 1.95), pure Rust. Status per crate-status.md:
  - Done: rev-walk and commit-graph traversal, read-only commitgraph file access (generation numbers, which keeps a 100k-commit walk fast), index↔worktree status (renames, untracked), tree↔tree diff (rename/copy detection, textconv), blame, three-way blob/tree/commit merge *computation*, opening linked worktrees and **creating** them.
  - Not done: checkout/switch/restore/reset orchestration, merge state persistence (`MERGE_HEAD`, continue/abort), **rebase**, **cherry-pick**, revert, stash, apply/am, bisect, push, moving/removing/repairing worktrees, client-side hooks, Bloom filters.
- **`git2`** 0.21.0: the crate is MIT/Apache; it links **libgit2** 1.9.8 (2026-12-15), which is GPL-2.0 **with linking exception**. The exception allows linking the compiled library into any program and distributing the result without GPL obligations. GPL still covers changes to libgit2's own source and distribution of libgit2 on its own. **An MIT app can link it.** Changes to libgit2 must stay GPL.
- **Recommendation**
  - Use **gix** for everything read-heavy and hot: the git graph (rev-walk plus commitgraph, streamed into the virtual table), status polling, diffs, branch and ref lists, worktree list and add.
  - **Shell out to `git`** for mutating workflows: rebase (including interactive), cherry-pick, revert, merge-with-conflicts, stash, checkout/switch/reset, fetch/pull/push, worktree remove/move. It gives exact git semantics for free, plus hooks, GPG/SSH signing, credential helpers and LFS. Running git as a separate process does not affect our licence.
  - **Runtime requirement and bundling trap.** Nyris needs a system `git` (Git for Windows on Windows). Shipping a git binary inside the installer creates GPL-2.0 distribution duties for that binary, such as a source offer. Default: don't bundle it; detect git and ask the user to install it.
  - Skip `git2`. It adds a C build on three operating systems for little gain over gix plus the CLI.

## 6. IPC and protocol

- **Transport.** Use `interprocess` 2.4.11 (0BSD OR Apache-2.0, 2026-11-30): local sockets map to Unix domain sockets or Windows named pipes, with tokio support. The relay uses WebSocket through `tokio-tungstenite` 0.30.0 (MIT) inside TLS. Frame the same messages identically over both transports, as length-prefixed frames.
- **Constraints that decide the format**
  - (a) High-rate **raw bytes** for PTY output.
  - (b) **Additive schema evolution**, because the Android and iOS apps release separately from the daemon.
  - (c) Sum types generated as **Kotlin sealed classes and Swift enums**.
  - (d) Messages: request/response, server-pushed events and streams.
- **Options**
  - **Protobuf: `prost` 0.14.6 + `prost-build`, Square Wire (Kotlin, Apache-2.0; Maven Central stable 7.2.2, 8.0.0-alpha04 published 2026-12-16), apple/swift-protobuf 1.44.0 (Apache-2.0, 2026-12-16).**
    - (a) `bytes` fields carry raw PTY output with no base64 cost.
    - (b) Field numbers give forward and backward compatibility.
    - (c) `oneof` becomes sealed classes in Wire and enums in swift-protobuf.
    - (d) Use one `Envelope { oneof { Request, Response, Event, StreamChunk } }` with request IDs and stream IDs.
    - All three generators are mature and actively maintained.
    - Skip tonic/gRPC; send plain frames over our own transport.
    - **Recommended.**
  - **JSON-RPC + `schemars` 1.2.3 → JSON Schema → quicktype v26.**
    - It matches ACP and Codex app-server conventions and is easy to debug.
    - It has two weak spots: PTY bytes need base64 or a second binary channel, and quicktype's output for serde-tagged enums in Kotlin and Swift is fragile.
    - It is the runner-up. **It would win** if we decide to push only rendered snapshots and low-rate events to mobile and keep terminal bytes on a separate binary sub-channel anyway.
  - **`typeshare`** 1.0.5 / CLI 1.13.4 (MIT OR Apache-2.0, 1Password): generates types for Kotlin, Swift, TypeScript and others, but only types. It has no wire format, versioning or binary story, so it is a complement at most.
  - **Cap'n Proto** (`capnp` 0.28.6, MIT) and **flatbuffers** 26.12.11 (Apache-2.0): fast zero-copy formats, but Kotlin and Swift codegen is either missing (capnproto-java was last pushed 2026-02 and has no real Kotlin/Swift support) or clunky (flatbuffers). Rust-centric. Avoid.
  - `uniffi` (MPL-2.0) is not an option: it shares Rust code over FFI, and the mobile apps are native and talk over the network.
- **Recommendation:** protobuf (`prost`) with a single versioned `Envelope`, a `protocol_version` plus capability negotiation in the handshake, and `.proto` files in a shared `nyris-protocol` crate/repo that generates Rust, Kotlin (Wire) and Swift (swift-protobuf). The CLI and desktop app use the same framing over `interprocess`.

## 7. Persistence and runtime

- **`rusqlite`** 0.44.0 (MIT, 2026-12-10, MSRV 1.89) with the `bundled` feature, so all three OSes get the same SQLite. It is synchronous: run it on a dedicated DB thread or in `spawn_blocking`, with WAL mode. For migrations use `rusqlite_migration` or hand-written `user_version` migrations.
- **`sqlx`** 0.9.1 (MIT OR Apache-2.0, MSRV 1.94) is async with compile-time-checked queries. That adds overhead (offline query cache, macros) that a single-user local daemon doesn't need. **Pick rusqlite.** Zed itself uses its own sqlez wrapper over SQLite.
- **`tokio`** 1.54.2 (MIT).
  - The daemon is plain tokio.
  - In the GPUI app, GPUI runs its own foreground and background executors (`gpui_scheduler`), not tokio. Bridge them the way Zed does with **`gpui_tokio`**: about 80 lines, Apache-2.0, in `zed-industries/zed/crates/gpui_tokio`, **not on crates.io**.
    - `gpui_tokio::init(cx)` creates a 2-worker tokio runtime stored as a GPUI global.
    - `Tokio::spawn(cx, fut)` returns a GPUI `Task`, and the tokio task is cancelled when the Task is dropped.
  - Vendor that file and keep its licence notice. The app should do little async work beyond the IPC client, since the daemon owns the heavy lifting.

## 8. Encrypted relay (later)

- **Recommended:** TLS 1.3 via `rustls` 0.23.49 and `tokio-rustls` 0.26.6, with **pinned keys**.
  - The daemon generates a long-term key and a self-signed cert (`rcgen` 0.14.12) and shows a QR code containing the endpoint and certificate fingerprint. The phone scans it and pins the fingerprint.
  - Android (OkHttp `CertificatePinner` or a custom `TrustManager`) and iOS (`URLSession` delegate / `Network.framework` `sec_protocol_options` verify block) can pin without any custom crypto.
  - Over a cloud relay that only forwards bytes, keep the TLS end-to-end between phone and daemon by tunnelling TLS inside the relay's WebSocket. The relay never sees plaintext.
- **Noise (`snow` 0.10.3, Apache-2.0 OR MIT)** is excellent in Rust, but its mobile counterparts are weak: noise-java (MIT, 148 stars, last pushed 2024-03), noise-kotlin (8 stars), and Swift packages with 4 to 10 stars. Avoid it unless we write the mobile side ourselves.
- **Tailscale-friendly.** Bind the daemon's relay listener to the tailnet interface or `0.0.0.0` with pinned-TLS auth. When the user runs Tailscale, the phone connects directly by MagicDNS name with no relay. There is a Rust implementation in preview (`tailscale/tailscale-rs`, BSD-3, `ts_*` crates 0.7.1, marked "preview, experimental"), and libtailscale is C (BSD-3-Clause). Don't embed either; rely on the system Tailscale client.
- **iroh** 1.7.0 (MIT OR Apache-2.0, QUIC + NAT traversal, "dial keys not IPs") would remove the need for our own relay. There are no first-class Kotlin or Swift libraries confirmed (Rust-centric), so mobile would need FFI. Revisit it only if we drop the native-only rule for the transport layer.

## Blockers and surprises

1. **The GPUI version is decided by gpui-kit.** Both pin `=0.3.0` today, and every GPUI bump has to wait for gpui-kit. The crates.io dependencies of `gpui-component` and `gpui-base` 1.0.0 confirm they use official `gpui =0.3.0`. Only the macros come from `gpui-pre-macros =0.3.16`.
2. **Claude agent stack is proprietary** (Anthropic Commercial Terms) even though the ACP adapter is Apache-2.0. Spawn at runtime, never bundle or redistribute.
3. `zed-industries/codex-acp` is **archived**. The adapter now lives at `@agentclientprotocol/codex-acp`, built on Codex App Server.
4. `portable-pty` has not had a crates.io release in 22 months. alacritty_terminal's own tty (with ConPTY) is the better PTY layer.
5. Production GPUI terminals all run **forks** of alacritty_terminal. Plan for a small fork.
6. gix still lacks rebase, cherry-pick, stash, checkout and push, so the hybrid with the git CLI is mandatory, not optional.
7. Toolchain: GPUI has no MSRV and the gpui repo pins Rust 1.100.0. Pin the latest stable in `rust-toolchain.toml`.
8. Lots of GPUI clones and ADEs appeared on GitHub in late 2026 (for example `Gentleman-Programming/gentle-shell-gpui`, which has **no licence**, so all rights reserved: don't copy). Check licences before reusing anything.
