<div align="center">

# Facegate

**Windows Hello–style face authentication for Linux, written in Rust.**

[![CI](https://github.com/Blipblopblopblop/facegate/actions/workflows/ci.yml/badge.svg)](https://github.com/Blipblopblopblop/facegate/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/Blipblopblopblop/facegate/badge)](https://scorecard.dev/viewer/?uri=github.com/Blipblopblopblop/facegate)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)
[![MSRV 1.88](https://img.shields.io/badge/MSRV-1.88-orange.svg)](docs/dev/DEVELOPMENT.md)

[Plan](docs/PLAN.md) · [Architecture](docs/ARCHITECTURE.md) · [Docs index](docs/INDEX.md) · [Inventory](docs/INVENTORY.md) · [Security model](docs/SECURITY_MODEL.md) · [Changelog](CHANGELOG.md)

</div>

> [!WARNING]
> **Preview: works, but not production-ready.** Face login works end to end on
> verified hardware (KDE lock screen, Plasma Login Manager / SDDM, sudo).
> Missing for production: liveness/anti-spoofing (a printed photo may be
> accepted), graphical enrolment like Windows Hello or Face ID, and distro
> packages. See the [roadmap](#roadmap).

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
sudo pacman -S rustup just clang pam     # Fedora / Debian: see docs/user/INSTALL.md
git clone https://github.com/Blipblopblopblop/facegate && cd facegate
just build && sudo just install && sudo systemctl enable --now facegated
sudo facegate enroll                     # look at the camera
facegate test                            # "Recognised (similarity 0.95) in 1.9s"
sudo facegate-pam enable kde             # lock screen; also: plasmalogin, sddm, sudo
```

Then press **Enter with an empty password** on the lock or login screen while
looking at the camera.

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
| M1 | Hardware: V4L2 capture, IR detection, emitter control | 🟡 working; automatic emitter sweep open |
| M2 | Recognition: YuNet + SFace on tract, enrolment | 🟡 working; latency and FAR evaluation open |
| M3 | Desktop integration: KDE lock screen ✅, Plasma Login / SDDM, sudo; **GUI enrolment** | 🟡 |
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
