# Inventory

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-INV-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

A controlled list of everything Facegate is made of, installs, stores and
depends on. Update this document in the same pull request as any change to
these items.

## 1. Software components

| ID | Component | Path | Artifact | Version | Status |
|---|---|---|---|---|---|
| C-01 | facegate-core | `crates/facegate-core` | library | 0.1.0 | Implemented |
| C-02 | facegate-camera | `crates/facegate-camera` | library | 0.1.0 | Discovery done; capture in M1 |
| C-03 | facegate-emitter | `crates/facegate-emitter` | library | 0.1.0 | Apply done; discovery in M1 |
| C-04 | facegate-vision | `crates/facegate-vision` | library | 0.1.0 | Interfaces only; M2 |
| C-05 | facegated | `crates/facegated` | `facegated` binary | 0.1.0 | Skeleton; pipeline in M2 |
| C-06 | pam-facegate | `crates/pam-facegate` | `pam_facegate.so` | 0.1.0 | Implemented |
| C-07 | facegate-cli | `crates/facegate-cli` | `facegate` binary | 0.1.0 | Partial; enrolment in M2 |

## 2. Installed files

| ID | Installed path | Source | Mode |
|---|---|---|---|
| F-01 | `/usr/bin/facegated` | C-05 | 0755 |
| F-02 | `/usr/bin/facegate` | C-07 | 0755 |
| F-03 | `/usr/lib/security/pam_facegate.so` (distro libdir may differ) | C-06 | 0644 |
| F-04 | `/usr/lib/systemd/system/facegated.service` | `packaging/systemd/` | 0644 |
| F-05 | `/etc/facegate/facegate.toml` | `packaging/config/` | 0644 |
| F-06 | `/usr/share/facegate/models/*.onnx` | model release (M2) | 0644 |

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
| D-04 | Lockout counters | `/var/lib/facegate/lockout/` | Operational | Expires after `lockout_secs` |
| D-05 | Runtime socket | `/run/facegate/facegated.sock` | None | Volatile |

## 5. Third-party dependencies (direct)

| Crate | Purpose | Licence |
|---|---|---|
| `serde`, `serde_json`, `toml` | Config and IPC serialisation | MIT OR Apache-2.0 |
| `thiserror`, `anyhow` | Error handling | MIT OR Apache-2.0 |
| `clap` | CLI parsing | MIT OR Apache-2.0 |
| `libc` | ioctl, getsockopt, getpwuid_r | MIT OR Apache-2.0 |
| `tracing`, `tracing-subscriber` | Logging | MIT |
| `ort` (planned, M2) | ONNX Runtime bindings | MIT OR Apache-2.0 |

System libraries: `libpam` (link-time, PAM module only) and glibc or musl.
The complete transitive list is checked by `cargo deny check` in CI against
[`deny.toml`](../deny.toml).

## 6. Model weights (planned, M2)

| ID | Model | Purpose | Licence | SHA-256 |
|---|---|---|---|---|
| W-01 | to be selected per ADR-0003 | Face detection | must be permissive | pinned at selection |
| W-02 | to be selected per ADR-0003 | Face embedding | must be permissive | pinned at selection |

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
