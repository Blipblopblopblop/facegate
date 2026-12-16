# Threat Model

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-SEC-002 | 1.3 | Approved | @Blipblopblopblop | 2026-12-16 |

Method: STRIDE per element of the data flow in [ARCHITECTURE.md](ARCHITECTURE.md).
Review this document for every change to the PAM module, daemon, IPC,
template store or liveness code.

## 1. Assets

| Asset | Why it matters |
|---|---|
| A1. Account access (especially root via `sudo`) | Main target |
| A2. Face templates | Biometric data; cannot be changed like a password |
| A3. Camera frames | Privacy; possibly sensitive surroundings |
| A4. Availability of login | Lockout is a denial of service |

## 2. Trust boundaries

1. Physical world → camera (presentation attacks).
2. Any local process → daemon socket.
3. PAM caller process → PAM module (runs in the caller's address space).
4. Filesystem → daemon (config, templates, models).
5. Upstream → build (dependencies, model weights, CI).

## 3. Threats and mitigations

| ID | STRIDE | Threat | Mitigation | Status |
|---|---|---|---|---|
| T1 | Spoofing | Printed photo or screen shown to the camera | IR-only default (screens appear black in IR); strobe liveness (face must brighten with the emitter); Tier C opt-in with warnings | Screens and replays: mitigated. Printed photos: **open** until an IR presentation-attack model (M4) |
| T2 | Spoofing | 3D mask | Partial: IR reflectance differs for many materials. Documented as residual risk. | Accepted risk |
| T3 | Spoofing | Unprivileged process asks the daemon to authenticate *another* user | `SO_PEERCRED` uid check | Done |
| T3b | Tampering | Someone at an unlocked session enrols their own face into the owner's account | Enrolment needs root or polkit `auth_self` (the owner's password, asked each time, no caching); polkit subject is the caller's pid + start time, so a recycled pid cannot reuse it | Done |
| T3c | Elevation of privilege | Abuse of the `pkexec facegate-pam` helper to edit arbitrary files | Requires admin authentication; service names restricted to plain file names in `/etc/pam.d` | Done |
| T4 | Spoofing | Fake daemon socket (attacker binds the path first) | Socket in `/run/facegate` created by systemd as root, 0755 dir | Done (packaging) |
| T5 | Tampering | Attacker swaps a template to enrol their own face | Store root-owned, 0600/0700; encryption plus MAC in M4 | Partial |
| T6 | Tampering | Malicious model weights | SHA-256 pinned weights (`fetch-models.sh`), installed root-owned read-only | Done |
| T7 | Tampering | Path traversal through the user name (`../`) | Strict user name validation before any path is built | Done |
| T8 | Repudiation | No record of who unlocked what | Structured journald log per attempt (no biometrics) | Basic logging done; structured in M4 |
| T9 | Information disclosure | Template theft enables cross-system matching | Encryption at rest bound to TPM2 or machine credentials | M4 |
| T10 | Information disclosure | Snapshots leak images | Off by default; 0600; rotation | Default done |
| T11 | Denial of service | Camera hangs and blocks login | Timeouts on attempts and IPC; PAM falls through | Done |
| T12 | Denial of service | Local flood of socket connections | Per-connection read timeout; connection cap and rate limit in M3 | Partial |
| T12b | Denial of service | Local user holds many `watch` subscriptions (one daemon thread each) | At most 4 per uid; bounded per-subscriber queues, slow subscribers lose events instead of delaying attempts | Done |
| T12c | Information disclosure | `watch` reveals other accounts' activity or enrolment previews | Per-subscriber filter: own account only; greeter accounts (`ui.greeter_users`) get authentication state of all accounts, never enrolment events or images | Done |
| T13 | Denial of service | Oversized or malicious IPC message | 256 KiB line limit; serde parsing; fuzzing in M4 | Partial |
| T14 | Elevation of privilege | Memory-safety bug in the PAM module inside `sudo` | Rust; minimal code; `catch_unwind`; few `unsafe` blocks, each with a SAFETY note | Done |
| T15 | Elevation of privilege | Daemon compromise via a camera or model parser bug | systemd sandbox, no network, no capabilities | Done (packaging) |
| T16 | Elevation of privilege | Brute force with many faces or photos | Per-user lockout (5 failures → 300 s) | Done in memory; persistent in M4 |
| T17 | Elevation of privilege | Face auth over SSH | `PAM_RHOST` check, `deny_remote = true` default | Done |
| T18 | Supply chain | Malicious crate or GitHub Action | cargo-deny, Dependabot, CODEOWNERS, Scorecard; release artefacts carry signed build-provenance attestations; pin actions by SHA in M5 | Partial |

## 4. Residual risks (accepted)

* A twin or a close relative may be accepted.
* Coercion: someone holds the laptop up to a sleeping or restrained user.
* High-quality 3D masks against Tier B and C.

These are inherent to face authentication and are stated in the README and
[SECURITY_MODEL.md](SECURITY_MODEL.md).
