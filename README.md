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
> **Beta (v0.2).** Face login works end to end on verified hardware (KDE lock
> screen, Plasma Login Manager / SDDM, sudo), with a Windows Hello–style setup
> app and IR strobe liveness that rejects screens and video replays. **A printed
> photo may still be accepted**: see the
> [security model](docs/SECURITY_MODEL.md#2-current-limitations-v0x) and the [roadmap](#roadmap).

## What it is

Facegate lets you unlock `sudo`, your login screen and screen locker by
looking at your camera. Your password still works every time.

* **Safe by design.** A tiny Rust PAM module talks to a sandboxed daemon. Every error falls through to the password.
* **Most hardware.** IR "Windows Hello" cameras, including ones whose IR emitter Linux leaves switched off, plus opt-in RGB webcams. See [hardware tiers](docs/SECURITY_MODEL.md#2-hardware-tiers).
* **Offline and private.** No network, no telemetry, templates instead of photos. See [PRIVACY.md](docs/PRIVACY.md).
* **Built for enterprise use.** Hardened systemd unit, threat model, ADRs, cargo-deny licence and advisory gates, and a controlled document register.

> Face authentication is convenience authentication. It is weaker than a strong
> password. Read the [security model](docs/SECURITY_MODEL.md) before deploying.

## Quick start

Arch / CachyOS:

```sh
git clone https://github.com/Blipblopblopblop/facegate && cd facegate/packaging/arch
makepkg -si
```

Other distributions, from source:

```sh
git clone https://github.com/Blipblopblopblop/facegate && cd facegate
just build && sudo just install && sudo systemctl enable --now facegated
```

Then open **Face Unlock** from the application menu, set up your face, and
choose where to use it (lock screen, login screen, sudo). Terminal equivalent:
`facegate enroll`, `facegate test`, `sudo facegate-pam enable kde`.

On the lock or login screen, look at the camera and press **Enter with an
empty password**.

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
| [`facegate-settings`](crates/facegate-settings) | **Face Unlock** setup app |

## Roadmap

| Milestone | Scope | Status |
|---|---|---|
| M0 | Foundation: workspace, CI, governance, docs, PAM, IPC | ✅ v0.1.0 |
| M1 | Hardware: V4L2 capture, IR detection, emitter control, automatic emitter setup | ✅ v0.2 |
| M2 | Recognition: YuNet + SFace on tract, enrolment, tracking | 🟡 working; FAR evaluation open |
| M3 | Desktop integration: KDE lock screen ✅, Plasma Login ✅, sudo ✅, GUI enrolment ✅, PAM messages ✅ | 🟡 distro PAM profiles open |
| M4 | Hardening: strobe liveness ✅, lockout ✅; printed-photo PAD, TPM template encryption, fuzzing | 🟡 |
| M5 | Packages: Arch ✅, provenance-attested releases ✅; deb, rpm, Nix, SBOM | 🟡 |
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
