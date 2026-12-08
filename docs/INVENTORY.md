# Inventory

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-INV-001 | 1.1 | Approved | @Blipblopblopblop | 2026-12-08 |

A controlled list of everything Facegate is made of, installs, stores and
depends on. Update this document in the same pull request as any change to
these items.

## 1. Software components

| ID | Component | Path | Artifact | Version | Status |
|---|---|---|---|---|---|
| C-01 | facegate-core | `crates/facegate-core` | library | 0.1.0 | Implemented |
| C-02 | facegate-camera | `crates/facegate-camera` | library | 0.1.0 | Discovery by capture format; V4L2 capture (GREY, YUYV) |
| C-03 | facegate-emitter | `crates/facegate-emitter` | library | 0.1.0 | XU descriptor parsing, probe, apply; automatic sweep pending |
| C-04 | facegate-vision | `crates/facegate-vision` | library | 0.1.0 | YuNet detection, alignment, SFace embedding (tract) |
| C-05 | facegated | `crates/facegated` | `facegated` binary | 0.1.0 | Authentication, enrolment, lockout; liveness pending (M4) |
| C-06 | pam-facegate | `crates/pam-facegate` | `pam_facegate.so` | 0.1.0 | Implemented |
| C-07 | facegate-cli | `crates/facegate-cli` | `facegate` binary | 0.1.0 | enroll, test, list, remove, devices, emitter-probe, doctor |
| C-08 | facegate-pam | `packaging/pam/facegate-pam.sh` | `facegate-pam` script | 0.1.0 | Enable/disable per PAM service |

## 2. Installed files

| ID | Installed path | Source | Mode |
|---|---|---|---|
| F-01 | `/usr/bin/facegated` | C-05 | 0755 |
| F-02 | `/usr/bin/facegate` | C-07 | 0755 |
| F-03 | `/usr/lib/security/pam_facegate.so` (distro libdir may differ) | C-06 | 0644 |
| F-04 | `/usr/lib/systemd/system/facegated.service` | `packaging/systemd/` | 0644 |
| F-05 | `/etc/facegate/facegate.toml` | `packaging/config/` | 0644 |
| F-06 | `/usr/share/facegate/models/*.onnx` | `packaging/models/fetch-models.sh` | 0644 |
| F-07 | `/usr/bin/facegate-pam` | C-08 | 0755 |
| F-08 | `/etc/facegate/emitters/*.toml` | `facegate emitter-probe` + admin | 0644 |
| F-09 | `/etc/pam.d/<service>` (line or override added by `facegate-pam`) | C-08 | 0644 |

## 3. Configuration items

All keys are in [user/CONFIGURATION.md](user/CONFIGURATION.md). The source of
truth is `crates/facegate-core/src/config.rs`. A unit test checks that the
shipped example file parses.

## 4. Runtime and personal data

| ID | Data | Location | Classification | Retention |
|---|---|---|---|---|
| D-01 | Face templates (embeddings) | `/var/lib/facegate/models/<user>.json` | **Biometric, special category** | Until `facegate remove` or uninstall |
| D-02 | Failure snapshots (opt-in) | `/var/lib/facegate/snapshots/` | Biometric | Rotated, max 20 per user (M4) |
| D-03 | Attempt log | journald | Operational (user, service, result, score) | System journal policy |
| D-04 | Lockout counters | Daemon memory (reset on restart; persistence planned M4) | Operational | Expires after `lockout_secs` |
| D-05 | Runtime socket | `/run/facegate/facegated.sock` | None | Volatile |

## 5. Third-party dependencies (direct)

| Crate | Purpose | Licence |
|---|---|---|
| `serde`, `serde_json`, `toml` | Config and IPC serialisation | MIT OR Apache-2.0 |
| `thiserror`, `anyhow` | Error handling | MIT OR Apache-2.0 |
| `clap` | CLI parsing | MIT OR Apache-2.0 |
| `libc` | ioctl, getsockopt, getpwuid_r | MIT OR Apache-2.0 |
| `tracing`, `tracing-subscriber` | Logging | MIT |
| `tract-onnx` | Pure-Rust ONNX inference (ADR-0005) | MIT OR Apache-2.0 |
| `v4l` | V4L2 capture (build needs libclang) | MIT |

System libraries: `libpam` (link-time, PAM module only) and glibc or musl.
The complete transitive list is checked by `cargo deny check` in CI against
[`deny.toml`](../deny.toml).

## 6. Model weights

Fetched and verified by `packaging/models/fetch-models.sh`; never committed.

| ID | Model | Purpose | Licence | SHA-256 |
|---|---|---|---|---|
| W-01 | OpenCV Zoo `face_detection_yunet_2023mar.onnx` | Face detection + 5 landmarks | MIT | `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4` |
| W-02 | OpenCV Zoo `face_recognition_sface_2021dec.onnx` | 128-d face embedding | Apache-2.0 | `0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79` |

## 7. External services

None. Facegate makes no network connections at runtime, and the daemon is
started with `PrivateNetwork=yes`.

## 8. CI/CD and repository assets

| Asset | Path |
|---|---|
| CI (fmt, clippy, test stable + MSRV, rustdoc, PAM export check, cargo-deny) | `.github/workflows/ci.yml` |
| OpenSSF Scorecard | `.github/workflows/scorecard.yml` |
| Dependabot | `.github/dependabot.yml` |
| Code owners | `.github/CODEOWNERS` |
| Issue and PR templates | `.github/ISSUE_TEMPLATE/`, `.github/PULL_REQUEST_TEMPLATE.md` |
| Dependency policy | `deny.toml` |
| Toolchain and style | `rust-toolchain.toml`, `rustfmt.toml`, `.editorconfig` |
| Task runner | `justfile` |
| Hardware database | `hardware/devices.toml` |

## 9. Documentation

The document register is [INDEX.md](INDEX.md).
