# Changelog

All notable changes to Facegate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/). Documentation revisions are
tracked separately in [docs/REVISION_HISTORY.md](docs/REVISION_HISTORY.md).

## [Unreleased]

### Added
- KWallet opens by itself after face and password logins (`facegate wallet-setup`, opt-in): the wallet's password becomes a random per-user key sealed with the TPM-bound template key, and a `pam_facegate.so kwallet` session line hands it to `pam_kwallet5`. Setup re-encrypts the wallet itself (no dialog, no pasting) and reopens it straight away; `facegate wallet-secret` shows the key, `facegate wallet-undo` reverts.
- Fixed: the login hook handed `pam_kwallet5` a derived key where it expects the password text, so the wallet stayed locked after setup. It now hands over the wallet password, and only when it opens the wallet, so a wallet that still uses the login password keeps opening with it.
- Fixed: the face scan indicator never started on the Plasma login screen: its KWin does not export `WAYLAND_DISPLAY`, so the unit's condition failed. The overlay now finds the compositor's socket itself.
- Restarting the daemon (updates) no longer asks for the password again; only a reboot does (`/run/facegate/passwords.json`).
- Hands-free lock screen: Plasma's built-in "Face" method (`kde-face` PAM stack, `noninteractive` module option) unlocks as soon as it recognises you, no Enter. The Face Unlock app's lock screen switch sets it up.
- Touch ID rules: face unlock stays off after a restart until the password is typed once (`security.password_after_boot`), and after 48 hours without it (`security.password_interval_hours`); typing the password ends a lockout. The PAM module reports password logins from `pam_setcred` (new `password_confirmed` request; `report_only` lines in login stacks).
- Template encryption at rest: XChaCha20-Poly1305 under a key sealed to the TPM2 as a systemd credential (`facegate-keygen`, `ImportCredential=`); existing files are sealed at daemon start.
- Face in system prompts: `polkit-1` switch in the app; adding a face still always needs the password.
- `facegate verify [--reason]`: "is it you?" for scripts and applications, through the system dialog (polkit action `io.github.blipblopblopblop.facegate.verify`).
- "Face Unlock" listed in System Settings → Security & Privacy.
- On-screen face scan indicator (`facegate-overlay`, ADR-0007): a Face ID style animation at the top of the screen while the camera looks for you (login screen, sudo, polkit, the Face Unlock app's test), turning green on success and shaking red on failure; and a centred panel with live preview and progress ring when a face is enrolled from the terminal (`facegate enroll`). Runs as a systemd user service in desktop sessions and in the Plasma Login Manager greeter. Not visible on the KDE lock screen yet.
- `watch` IPC request: the daemon streams authentication and enrolment events, filtered per subscriber; `ui.greeter_users` lists login-screen accounts allowed to see every account's scan state.
- Working face authentication: V4L2 capture, YuNet detection, 5-point alignment, SFace embeddings on tract (pure Rust), N-consecutive-match loop with dark-frame skipping.
- `facegate enroll | test | list | remove` over new IPC requests.
- **Face Unlock** settings app (`facegate-settings`): native KDE app (Qt Quick + Kirigami, Rust backend through cxx-qt, ADR-0006) with a circular live preview, segmented progress ring, guidance hints, face list, test button, and switches for lock screen / login screen / sudo (via `pkexec facegate-pam`). `--screenshot <file>` renders it off-screen for documentation.
- Self-service enrolment: a user may enrol their own face after confirming their own password through polkit (`io.github.blipblopblopblop.facegate.enroll`, `auth_self`); enrolling another account still needs root.
- Streaming enrolment progress (`Progress` IPC messages with an optional preview image); the CLI shows a progress bar. Closing the client cancels enrolment.
- Strobe liveness check: the face must brighten when the camera's IR emitter fires (lit vs. unlit frame), which rejects phone/monitor screens and unlit replays. `security.require_liveness` (default on) refuses cameras that do not strobe.
- Pose-diversity sampling during enrolment (samples must differ in head pose).
- PAM messages: "Looking for your face…" and the result, shown on login/lock screens and in sudo (`core.show_messages`). Users without an enrolled face see nothing.
- `facegate emitter-configure`: automatic search for the IR emitter control on unknown cameras; saves `/etc/facegate/emitters/<vendor>-<product>.toml`.
- Built-in hardware database: verified emitter settings apply automatically, without a config file.
- Arch Linux `PKGBUILD` (`just package`), desktop entry, polkit policy, and a tag-triggered release workflow with SLSA build-provenance attestations.
- IR emitter support: UVC extension-unit discovery from USB descriptors, `facegate emitter-probe`, configs in `/etc/facegate/emitters/` applied before every capture.
- IR camera detection by capture format (GREY) instead of name.
- `facegate-pam` script to enable/disable Facegate per PAM service (kde, plasmalogin, sddm, sudo, …).
- Verified model download script with pinned SHA-256 hashes; `just build` / `sudo just install`.
- `pamtest` example to exercise PAM stacks through the real libpam.
- Per-user in-memory lockout.
- Hardware database entry: Dell Latitude 3440 (Microdia 0c45:674c).

### Changed
- **Breaking:** MSRV raised to 1.88 (needed for the patched `time` crate, RUSTSEC-2026-0009).
- Default recognition threshold 0.55 → 0.5 (SFace cosine similarity).
- Version 0.2.0.
- Faster attempts: two-stage detection at 320 px with face tracking between frames, cached camera choice, `camera.warmup_frames` default 5 → 0.
- Emitter configs match cameras by USB id (`usb_id`), so they survive `/dev/videoN` renumbering; `device` is now optional.
- IPC message limit 64 KiB → 256 KiB (preview images).

### Fixed
- Face unlock failed in daylight with "this camera does not strobe its IR emitter": sunlight's infrared lifted the emitter's off-phase frames (≈ 23) above the fixed darkness cut-off (12). Lit and unlit frames are now told apart relative to the last lit frame.

### Security
- `facegate-pam` rejects service names that are not plain file names (it is now reachable through `pkexec`).
- GUI toolkit font licences (OFL-1.1, Ubuntu Font Licence) allowed for that crate only in `deny.toml`.
- Daemon logs no longer contain ANSI colour codes in journald.

## [0.1.0] - 2026-12-08

### Added
- Cargo workspace with seven crates: `facegate-core`, `facegate-camera`, `facegate-emitter`, `facegate-vision`, `facegated`, `pam-facegate`, `facegate-cli`.
- Configuration file with validated defaults (`/etc/facegate/facegate.toml`).
- Embedding normalisation and cosine template matching.
- Per-user template store with path-safe user name validation.
- JSON-lines IPC protocol over a Unix socket, with a 64 KiB message limit.
- `facegated` daemon with `SO_PEERCRED` caller authorisation.
- `pam_facegate.so`: remote-session refusal, timeouts, panic containment, fail-safe return codes.
- UVC extension-unit ioctl wrapper and emitter configuration apply.
- `facegate` CLI: `devices`, `status`, `check-config`, `emitter-apply`, `doctor`.
- Hardened systemd unit and annotated default configuration.
- CI (fmt, clippy, tests on stable and MSRV 1.88, rustdoc, PAM export check, cargo-deny), OpenSSF Scorecard, Dependabot.
- Documentation set: plan, architecture, inventory, index, revision history, security model, threat model, privacy, hardware, ADRs 0001–0004, user and developer guides.

[Unreleased]: https://github.com/Blipblopblopblop/facegate/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/Blipblopblopblop/facegate/releases/tag/v0.1.0
