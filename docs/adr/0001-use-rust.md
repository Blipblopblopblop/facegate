# ADR-0001: Use Rust for all components

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| FG-ADR-0001 | Accepted | 2026-12-08 | @Blipblopblopblop |

## Context
Facegate's PAM module is loaded into `sudo`, `login`, display managers and
screen lockers, often as root. A memory-safety bug there is a root exploit.
The daemon parses camera frames and model files, which is classic attack
surface. Howdy uses Python, OpenCV and dlib, which causes frequent breakage on
distro Python upgrades and slow cold starts.

## Decision
Write every component in Rust (edition 2024, MSRV 1.85). Use `unsafe` only
for FFI (PAM, ioctl, getsockopt). Every `unsafe` block carries a `SAFETY:`
comment, which clippy enforces.

## Alternatives considered
* **C/C++**: native PAM and V4L2 support, but no memory safety. Rejected.
* **Python** (Howdy's approach): fast to prototype, but an interpreter in the auth path, packaging pain and weak sandboxing. Rejected.
* **Go**: memory safe, but a cgo-heavy PAM module and a runtime inside every PAM caller (threads, signals) are a poor fit. Rejected.
* **Zig**: promising but less mature ecosystem for ONNX. Rejected for now.

## Consequences
* Mature crates exist for ONNX (`ort`), CLI (`clap`), serialisation (`serde`) and FFI (`libc`).
* The PAM module is a small `cdylib` with no runtime.
* Contributors need Rust skills. Mitigated by [dev/DEVELOPMENT.md](../dev/DEVELOPMENT.md).
