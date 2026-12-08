# Testing Strategy

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-DEV-002 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

| Level | What | Where | When |
|---|---|---|---|
| Unit | Config parsing, matching math, IPC framing, user validation, ioctl numbers, PAM code mapping | `#[cfg(test)]` in each crate | Every PR (CI) |
| Integration | Daemon ⇄ client over a real socket, in a temp dir | `crates/*/tests/` (M2) | Every PR |
| Contract | PAM module exports `pam_sm_authenticate` and `pam_sm_setcred` | CI `nm -D` step | Every PR |
| Fuzz | IPC parser, config loader | `fuzz/` with cargo-fuzz (M4) | Nightly |
| Hardware-in-the-loop | Capture, emitter, end-to-end unlock | Self-hosted runner with reference laptops (M3) | Release candidates |
| Biometric evaluation | FAR/FRR on evaluation sets, PAD attack set | `eval/` scripts (M2/M4); datasets never committed | Each model change |
| Distro | Install, enrol, sudo on Debian, Fedora, Arch VMs | Release workflow (M5) | Releases |

**Rules:** tests must not need a camera, root or network unless marked
`#[ignore]` and documented. Biometric test data must have a licence allowing
it and is never stored in the repository.
