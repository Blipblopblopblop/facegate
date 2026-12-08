# Changelog

All notable changes to Facegate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/). Documentation revisions are
tracked separately in [docs/REVISION_HISTORY.md](docs/REVISION_HISTORY.md).

## [Unreleased]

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
- CI (fmt, clippy, tests on stable and MSRV 1.85, rustdoc, PAM export check, cargo-deny), OpenSSF Scorecard, Dependabot.
- Documentation set: plan, architecture, inventory, index, revision history, security model, threat model, privacy, hardware, ADRs 0001–0004, user and developer guides.

[Unreleased]: https://github.com/Blipblopblopblop/facegate/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/Blipblopblopblop/facegate/releases/tag/v0.1.0
