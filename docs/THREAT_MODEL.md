# Threat Model

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-SEC-002 | 1.6 | Approved | @Blipblopblopblop | 2026-12-17 |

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
| T3b | Tampering | Someone at an unlocked session enrols their own face into the owner's account | Enrolment needs root or polkit `auth_self` (the owner's password, asked each time, no caching); polkit subject is the caller's pid + start time, so a recycled pid cannot reuse it; with face enabled for `polkit-1`, the daemon refuses the face for that prompt | Done |
| T3d | Spoofing | Process in the user's session sends `password_confirmed` to keep face unlock armed | Accepted: it already controls the session; the rule targets attackers without one (restart, 48 h) | Accepted risk |
| T3c | Elevation of privilege | Abuse of the `pkexec facegate-pam` helper to edit arbitrary files | Requires admin authentication; service names restricted to plain file names in `/etc/pam.d` | Done |
| T4 | Spoofing | Fake daemon socket (attacker binds the path first) | Socket in `/run/facegate` created by systemd as root, 0755 dir | Done (packaging) |
| T5 | Tampering | Attacker swaps a template to enrol their own face | Store root-owned, 0600/0700; AEAD encryption (Poly1305 tag) under a TPM-sealed key; the user name is authenticated data, so a file moved to another account does not open | Done (with `facegate-keygen`) |
| T6 | Tampering | Malicious model weights | SHA-256 pinned weights (`fetch-models.sh`), installed root-owned read-only | Done |
| T7 | Tampering | Path traversal through the user name (`../`) | Strict user name validation before any path is built | Done |
| T8 | Repudiation | No record of who unlocked what | Structured journald log per attempt (no biometrics) | Basic logging done; structured in M4 |
| T9b | Information disclosure | Wallet secret obtained to open someone's KWallet | Sealed at rest with the TPM-bound key; handed only to root (the login PAM session) or to the user after polkit with the password (the face is refused for that prompt); never logged | Done |
| T9d | Information disclosure | Old wallet copy left by `wallet-setup` | The backup is the unchanged wallet, still encrypted with the old (login) password, 0600 in the user's KWallet directory; the user is told to delete it | Accepted risk |
| T9c | Elevation of privilege | Face spoof at the login screen now also opens KWallet | Inherent to Touch ID style unlock; same bar as the session itself, plus the password rules (restart, 48 h, lockout) | Accepted risk |
| T9 | Information disclosure | Template theft enables cross-system matching | Encryption at rest; key is a systemd credential sealed to the TPM2 and host key | Done (with `facegate-keygen`) |
| T10 | Information disclosure | Snapshots leak images | Off by default; 0600; rotation | Default done |
| T11 | Denial of service | Camera hangs and blocks login | Timeouts on attempts and IPC; PAM falls through | Done |
| T12 | Denial of service | Local flood of socket connections | Per-connection read timeout; connection cap and rate limit in M3 | Partial |
| T12b | Denial of service | Local user holds many `watch` subscriptions (one daemon thread each) | At most 4 per uid; bounded per-subscriber queues, slow subscribers lose events instead of delaying attempts | Done |
| T12c | Information disclosure | `watch` reveals other accounts' activity or enrolment previews | Per-subscriber filter: own account only; greeter accounts (`ui.greeter_users`) get authentication state of all accounts, never enrolment events or images | Done |
| T13 | Denial of service | Oversized or malicious IPC message | 256 KiB line limit; serde parsing; fuzzing in M4 | Partial |
| T14 | Elevation of privilege | Memory-safety bug in the PAM module inside `sudo` | Rust; minimal code; `catch_unwind`; few `unsafe` blocks, each with a SAFETY note | Done |
| T15 | Elevation of privilege | Daemon compromise via a camera or model parser bug | systemd sandbox, no network, no capabilities | Done (packaging) |
| T16 | Elevation of privilege | Brute force with many faces or photos | Per-user lockout (5 failures → 300 s or until the password); face off after a restart until the password is typed, and after 48 h without it | Done |
| T17 | Elevation of privilege | Face auth over SSH | `PAM_RHOST` check, `deny_remote = true` default | Done |
| T18 | Supply chain | Malicious crate or GitHub Action | cargo-deny, Dependabot, CODEOWNERS, Scorecard; release artefacts carry signed build-provenance attestations; pin actions by SHA in M5 | Partial |

## 4. Residual risks (accepted)

* A twin or a close relative may be accepted.
* Coercion: someone holds the laptop up to a sleeping or restrained user.
* High-quality 3D masks against Tier B and C.

These are inherent to face authentication and are stated in the README and
[SECURITY_MODEL.md](SECURITY_MODEL.md).
