<div align="center">

# Facegate

**Windows Hello–style face authentication for Linux, written in Rust.**

[![CI](https://github.com/Blipblopblopblop/facegate/actions/workflows/ci.yml/badge.svg)](https://github.com/Blipblopblopblop/facegate/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/Blipblopblopblop/facegate/badge)](https://scorecard.dev/viewer/?uri=github.com/Blipblopblopblop/facegate)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV 1.85](https://img.shields.io/badge/MSRV-1.85-orange.svg)](docs/dev/DEVELOPMENT.md)

[Plan](docs/PLAN.md) · [Architecture](docs/ARCHITECTURE.md) · [Docs index](docs/INDEX.md) · [Inventory](docs/INVENTORY.md) · [Security model](docs/SECURITY_MODEL.md) · [Changelog](CHANGELOG.md)

</div>

> [!WARNING]
> **Developer preview (v0.1).** The PAM module, daemon, IPC, configuration and
> IR emitter layer work. Enrolment and recognition arrive in milestone **M2**.
> Until then every request falls through to your password.

## What it is

Facegate lets you unlock `sudo`, your login screen and screen locker by
looking at your camera. Your password still works every time.

* **Safe by design.** A tiny Rust PAM module talks to a sandboxed daemon. Every error falls through to the password.
* **Most hardware.** IR "Windows Hello" cameras, including ones whose IR emitter Linux leaves switched off, plus opt-in RGB webcams. See [hardware tiers](docs/SECURITY_MODEL.md#2-hardware-tiers).
* **Offline and private.** No network, no telemetry, templates instead of photos. See [PRIVACY.md](docs/PRIVACY.md).
* **Built for enterprise use.** Hardened systemd unit, threat model, ADRs, cargo-deny licence and advisory gates, and a controlled document register.

> Face authentication is convenience authentication. It is weaker than a strong
> password. Read the [security model](docs/SECURITY_MODEL.md) before deploying.

## Quick start (from source)

```sh
sudo pacman -S rustup just pam        # or see docs/user/INSTALL.md for Fedora / Debian
git clone https://github.com/Blipblopblopblop/facegate && cd facegate
just check                            # fmt, clippy, tests, cargo-deny
facegate devices                      # after `sudo just install`
```

Full guide: [docs/user/INSTALL.md](docs/user/INSTALL.md).

## Architecture

```text
sudo / GDM / SDDM / swaylock ──PAM──► pam_facegate.so ──Unix socket──► facegated ──► camera · IR emitter · ONNX models
```

| Crate | Role |
|---|---|
| [`facegate-core`](crates/facegate-core) | Config, IPC protocol, matching, template store |
| [`facegate-camera`](crates/facegate-camera) | V4L2 discovery and capture |
| [`facegate-emitter`](crates/facegate-emitter) | IR emitter control through UVC extension units |
| [`facegate-vision`](crates/facegate-vision) | Detection, embedding and liveness pipeline |
| [`facegated`](crates/facegated) | Sandboxed system daemon |
| [`pam-facegate`](crates/pam-facegate) | `pam_facegate.so` |
| [`facegate-cli`](crates/facegate-cli) | `facegate` admin and diagnostics tool |

## Roadmap

| Milestone | Scope | Status |
|---|---|---|
| M0 | Foundation: workspace, CI, governance, docs, PAM, IPC | ✅ v0.1.0 |
| M1 | Hardware: V4L2 capture, IR detection, emitter auto-discovery | ⏳ |
| M2 | Recognition: ONNX detection, embedding, enrolment | ⏳ |
| M3 | Desktop integration: GDM, SDDM, lockers, polkit | ⏳ |
| M4 | Hardening: liveness, lockout, TPM template encryption, fuzzing | ⏳ |
| M5 | Packages: deb, rpm, AUR, Nix; signed releases and SBOM | ⏳ |
| M6 | 1.0 GA | ⏳ |

Details and acceptance criteria: [docs/PLAN.md](docs/PLAN.md).

## Contributing

Hardware reports are the most valuable contribution right now. Open a
[hardware report](https://github.com/Blipblopblopblop/facegate/issues/new?template=hardware_report.yml).
For code, see [CONTRIBUTING.md](CONTRIBUTING.md). Report security issues
privately: [SECURITY.md](SECURITY.md).

## Acknowledgements

Facegate builds on ideas from [Howdy](https://github.com/boltgolt/howdy)
(PAM face authentication on Linux) and
[linux-enable-ir-emitter](https://github.com/EmixamPP/linux-enable-ir-emitter)
(enabling IR emitters through UVC extension units). No code is copied from
either project.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT License](LICENSE-MIT), at your option. Unless you state otherwise, any
contribution you submit for inclusion is dual licensed as above, without
additional terms or conditions.
