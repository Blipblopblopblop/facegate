# Revision History

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-REF-001 | living | Living | @Blipblopblopblop | 2026-12-09 |

This log records changes to **controlled documents** (see [INDEX.md](INDEX.md)).
Software releases are recorded in [CHANGELOG.md](../CHANGELOG.md).

## Rules

* Editorial fixes (typos, links) bump the minor revision: 1.0 → 1.1.
* Changes to requirements, design, security posture or procedures bump the major revision: 1.x → 2.0.
* Every revision is a pull request. Add a row here and update the document's header in the same PR.
* Newest entries first.

## Log

| Date | Document ID | Rev | Author | Change | PR / commit |
|---|---|---|---|---|---|
| 2026-12-17 | FG-ARC-001 | 1.6 | @Blipblopblopblop | Wallet re-encryption, fail-safe login hook | feat/face-login |
| 2026-12-17 | FG-SEC-002 | 1.6 | @Blipblopblopblop | T9d wallet backup | feat/face-login |
| 2026-12-17 | FG-INV-001 | 1.6 | @Blipblopblopblop | sha1, rustix, Blowfish tables | feat/face-login |
| 2026-12-17 | FG-USR-001 | 1.6 | @Blipblopblopblop | Automatic `wallet-setup` | feat/face-login |
| 2026-12-17 | FG-USR-002 | 1.5 | @Blipblopblopblop | `password_after_boot` survives daemon restarts | feat/face-login |
| 2026-12-16 | FG-ARC-001 | 1.5 | @Blipblopblopblop | KWallet key hand-over, `wallet_secret` | feat/face-login |
| 2026-12-16 | FG-SEC-001 | 2.2 | @Blipblopblopblop | SP-6c KWallet | feat/face-login |
| 2026-12-16 | FG-SEC-002 | 1.5 | @Blipblopblopblop | T9b, T9c | feat/face-login |
| 2026-12-16 | FG-INV-001 | 1.5 | @Blipblopblopblop | pbkdf2, sha2 | feat/face-login |
| 2026-12-16 | FG-USR-001 | 1.5 | @Blipblopblopblop | `facegate wallet-setup` | feat/face-login |
| 2026-12-16 | FG-SEC-001 | 2.1 | @Blipblopblopblop | Touch ID rules (password after restart / 48 h / lockout), password-only enrolment prompts, template encryption done | feat/face-login |
| 2026-12-16 | FG-SEC-002 | 1.4 | @Blipblopblopblop | T3b, T3d, T5, T9, T16 updated for encryption and password rules | feat/face-login |
| 2026-12-16 | FG-ARC-001 | 1.4 | @Blipblopblopblop | `password_confirmed`, kde-face stack, sealed templates | feat/face-login |
| 2026-12-16 | FG-ADR-0007 | 1.1 | @Blipblopblopblop | Lock screen uses kscreenlocker's Face method | feat/face-login |
| 2026-12-16 | FG-INV-001 | 1.4 | @Blipblopblopblop | keygen, credential, System Settings entry, kde-face | feat/face-login |
| 2026-12-16 | FG-USR-001, FG-USR-002 | 1.4 | @Blipblopblopblop | Hands-free lock screen, polkit, verify, password rules | feat/face-login |
| 2026-12-16 | FG-ADR-0007 | 1.0 | @Blipblopblopblop | New: on-screen scan overlay driven by daemon events | feat/face-login |
| 2026-12-16 | FG-IDX-001 | 1.3 | @Blipblopblopblop | Register ADR-0007 | feat/face-login |
| 2026-12-16 | FG-ARC-001 | 1.3 | @Blipblopblopblop | `watch` IPC request, events, facegate-overlay | feat/face-login |
| 2026-12-16 | FG-SEC-002 | 1.3 | @Blipblopblopblop | Threats T12b, T12c for event subscriptions | feat/face-login |
| 2026-12-16 | FG-INV-001 | 1.3 | @Blipblopblopblop | facegate-overlay crate, user unit, desktop entry | feat/face-login |
| 2026-12-16 | FG-USR-001, FG-USR-002 | 1.3 | @Blipblopblopblop | On-screen indicator; `ui.greeter_users` | feat/face-login |
| 2026-12-09 | FG-ADR-0006 | 1.0 | @Blipblopblopblop | New: native Qt/Kirigami settings app through cxx-qt (replaces egui) | feat/face-login |
| 2026-12-09 | FG-IDX-001 | 1.2 | @Blipblopblopblop | Register ADR-0006 | feat/face-login |
| 2026-12-09 | FG-SEC-001 | 2.0 | @Blipblopblopblop | Strobe liveness implemented and measured; printed-photo limit and glint result documented; polkit self-enrolment | feat/face-login |
| 2026-12-09 | FG-SEC-002 | 1.2 | @Blipblopblopblop | Threats updated for polkit enrolment, strobe liveness and pkexec helper | feat/face-login |
| 2026-12-09 | FG-ARC-001 | 1.2 | @Blipblopblopblop | Settings app, streaming progress, emitter auto-setup, tracking pipeline | feat/face-login |
| 2026-12-09 | FG-INV-001 | 1.2 | @Blipblopblopblop | facegate-settings crate, polkit/desktop/Arch packaging, release workflow | feat/face-login |
| 2026-12-09 | FG-USR-001, FG-USR-002 | 1.2 | @Blipblopblopblop | Arch package and Face Unlock app; `show_messages`, `warmup_frames` 0, `usb_id` | feat/face-login |
| 2026-12-09 | FG-HW-001 | 1.2 | @Blipblopblopblop | `facegate emitter-configure` and built-in database | feat/face-login |
| 2026-12-09 | FG-PLN-001 | 1.2 | @Blipblopblopblop | M3 delivered (GUI, liveness, speed, messages, packaging) | feat/face-login |
| 2026-12-08 | FG-ADR-0005 | 1.0 | @Blipblopblopblop | New: tract replaces ONNX Runtime; measured latency | feat/face-login |
| 2026-12-08 | FG-ADR-0003 | 1.1 | @Blipblopblopblop | Models selected (YuNet MIT, SFace Apache-2.0); runtime superseded by ADR-0005 | feat/face-login |
| 2026-12-08 | FG-PLN-001 | 1.1 | @Blipblopblopblop | M1–M3 progress; GUI enrolment added to M3 | feat/face-login |
| 2026-12-08 | FG-ARC-001 | 1.1 | @Blipblopblopblop | Enrol/list/remove IPC; dark-frame skipping | feat/face-login |
| 2026-12-08 | FG-INV-001 | 1.1 | @Blipblopblopblop | New components, files, dependencies and pinned model hashes | feat/face-login |
| 2026-12-08 | FG-SEC-001, FG-SEC-002 | 1.1 | @Blipblopblopblop | Current limitations (no liveness yet), root-only enrolment, lockout status | feat/face-login |
| 2026-12-08 | FG-HW-001 | 1.1 | @Blipblopblopblop | Dell Latitude 3440 verified; compatibility matrix; keyring note | feat/face-login |
| 2026-12-08 | FG-USR-001, FG-USR-002 | 1.1 | @Blipblopblopblop | Real install/enrol/enable steps; new config keys | feat/face-login |
| 2026-12-08 | FG-IDX-001 | 1.1 | @Blipblopblopblop | Register ADR-0005 | feat/face-login |
| 2026-12-08 | FG-GOV-001…008 | 1.0 | @Blipblopblopblop | Initial governance set: README, CONTRIBUTING, CoC, GOVERNANCE, SECURITY, SUPPORT, CHANGELOG, licences | initial commit |
| 2026-12-08 | FG-PLN-001 | 1.0 | @Blipblopblopblop | Initial project plan: goals, milestones M0–M6, risks, metrics | initial commit |
| 2026-12-08 | FG-ARC-001 | 1.0 | @Blipblopblopblop | Initial architecture | initial commit |
| 2026-12-08 | FG-INV-001 | 1.0 | @Blipblopblopblop | Initial inventory | initial commit |
| 2026-12-08 | FG-IDX-001 | 1.0 | @Blipblopblopblop | Document register created | initial commit |
| 2026-12-08 | FG-REF-002 | 1.0 | @Blipblopblopblop | Glossary | initial commit |
| 2026-12-08 | FG-SEC-001, FG-SEC-002 | 1.0 | @Blipblopblopblop | Security model, hardware tiers and threat model | initial commit |
| 2026-12-08 | FG-PRV-001 | 1.0 | @Blipblopblopblop | Privacy and biometric data handling | initial commit |
| 2026-12-08 | FG-HW-001 | 1.0 | @Blipblopblopblop | Hardware support and database schema | initial commit |
| 2026-12-08 | FG-USR-001…003 | 1.0 | @Blipblopblopblop | User guides | initial commit |
| 2026-12-08 | FG-DEV-001…003 | 1.0 | @Blipblopblopblop | Developer guides | initial commit |
| 2026-12-08 | FG-ADR-0001…0004 | 1.0 | @Blipblopblopblop | First four architecture decisions | initial commit |
