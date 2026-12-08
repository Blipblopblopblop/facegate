# Facegate Project Plan

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-PLN-001 | 1.2 | Approved | @Blipblopblopblop | 2026-12-09 |

## 1. Purpose

Facegate gives Linux the "look at the screen to unlock" experience Windows
Hello offers: face authentication for `sudo`, login, display managers and
screen lockers, on as many laptops and webcams as possible. It is written in
Rust, works fully offline, and keeps the password as a fallback in every case.

## 2. Background and prior art

| Project | What it does well | What Facegate does differently |
|---|---|---|
| [Howdy](https://github.com/boltgolt/howdy) | Proven PAM face auth; large user base | Rust instead of Python + dlib: no interpreter or C++ build in the PAM path, fewer distro breakages. A daemon owns the camera so the PAM module stays tiny. Liveness and per-user lockout are built in. |
| [linux-enable-ir-emitter](https://github.com/EmixamPP/linux-enable-ir-emitter) | Switches on IR emitters by finding the right UVC extension-unit control | Same technique, integrated: emitter configuration is applied automatically before each capture and shared through a hardware database. |

Neither project's code is copied. Both are MIT licensed and credited as
inspiration in [`README.md`](../README.md).

## 3. Goals and non-goals

**Goals**

1. Authenticate in under 1.5 s on a typical IR laptop camera (p95).
2. Work on most hardware: IR cameras with emitter control (Tier A), IR cameras without it (Tier B), and RGB webcams as an explicit, weaker opt-in (Tier C). See [SECURITY_MODEL.md](SECURITY_MODEL.md).
3. Make failure safe. Any error falls through to the password and never locks the user out.
4. Run offline. No network access, no telemetry, and biometric data never leaves the machine.
5. Ship native packages for Debian/Ubuntu, Fedora, Arch and NixOS.

**Non-goals**

* Replacing passwords for disk encryption (LUKS) or remote login (SSH).
* Identifying people. Facegate only verifies one claimed user.
* Windows or macOS support.

## 4. Language decision

Rust. The full reasoning is in [ADR-0001](adr/0001-use-rust.md). In short:
the PAM module runs inside every privileged login path, so memory safety is a
security requirement. Rust also offers good ONNX Runtime bindings (`ort`) and
direct V4L2/UVC ioctl access through `libc`, and it builds a single native
binary with no runtime to install.

## 5. Architecture summary

```text
 sudo / login / GDM / SDDM / swaylock / hyprlock
        │  PAM
        ▼
 pam_facegate.so ──JSON over Unix socket (SO_PEERCRED)──► facegated (systemd)
                                                          ├─ camera   (V4L2)
                                                          ├─ emitter  (UVC XU)
                                                          ├─ vision   (ONNX: detect → align → embed → liveness)
                                                          └─ store    (/var/lib/facegate, 0700)
 facegate (CLI) ────────────────same socket─────────────────┘
```

Details: [ARCHITECTURE.md](ARCHITECTURE.md).

## 6. Work breakdown and milestones

Each milestone is a GitHub milestone. Issues are labelled by area (`area:pam`,
`area:camera`, `area:vision` and so on).

### M0: Foundation (done in v0.1.0)

| ID | Deliverable | Status |
|---|---|---|
| M0.1 | Repository governance: licences, CoC, security policy, CODEOWNERS, templates | ✅ |
| M0.2 | Cargo workspace with 7 crates, lints, MSRV 1.88 | ✅ |
| M0.3 | CI: fmt, clippy, tests on stable + MSRV, rustdoc, cargo-deny, Scorecard, Dependabot | ✅ |
| M0.4 | Core types: config, embeddings, template store, IPC protocol | ✅ |
| M0.5 | Daemon skeleton with peer-credential authorisation | ✅ |
| M0.6 | PAM module with safe fall-through and remote-session refusal | ✅ |
| M0.7 | UVC XU ioctl layer and emitter config apply | ✅ |
| M0.8 | Documentation set: plan, architecture, inventory, threat model, ADRs | ✅ |

### M1: Hardware layer (done for UVC cameras)

Done: M1.1 capture (GREY/YUYV), M1.2 IR detection by format, M1.3 partly (descriptor parsing and probe; the brightness sweep is manual), M1.4 partly (persistence in `/etc/facegate/emitters/`). Verified on Dell Latitude 3440.

| ID | Deliverable | Acceptance criteria |
|---|---|---|
| M1.1 | V4L2 capture (`GREY`, `Y8`, `Y16`, `YUYV`, `MJPG`) | Captures 30 frames from IR and RGB cameras on three reference machines |
| M1.2 | IR detection by format probing instead of name heuristics | Correctly classifies every device in the reference set |
| M1.3 | Emitter discovery: enumerate XU units from USB descriptors, try candidate control values, confirm the emitter by frame brightness change | Finds a working config on at least three emitter-off cameras with no manual input |
| M1.4 | `facegate emitter configure` interactive flow plus persistence in `/etc/facegate/emitters/` | Survives reboot and suspend/resume |
| M1.5 | Hardware database format and CI validation of `hardware/devices.toml` | Schema check in CI |

### M2: Recognition pipeline (mostly done)

Done: M2.2–M2.7 using YuNet + SFace on tract (ADR-0005). Open: M2.1 is replaced by ADR-0005; the latency target (p95 < 1.5 s) is not yet met (currently about 2.0 s); FAR evaluation is pending.

| ID | Deliverable | Acceptance criteria |
|---|---|---|
| M2.1 | ONNX Runtime integration (`ort`, CPU EP; optional OpenVINO) | Inference works on x86_64 and aarch64 |
| M2.2 | Face detection (YuNet-class detector) with 5-point landmarks | ≥ 99% detection on the internal frontal test set |
| M2.3 | Alignment (similarity transform to a 112×112 crop) | Unit tested against reference crops |
| M2.4 | Embedding model (permissively licensed, e.g. SFace-class) | Licence checked and recorded in [ADR-0003](adr/0003-onnx-runtime-and-models.md); FAR ≤ 1:50 000 at the default threshold on the evaluation set |
| M2.5 | `facegate enroll / test / remove / list` | Multi-face enrolment per user |
| M2.6 | Daemon authentication state machine (warm-up, N consecutive matches, timeout) | p95 latency < 1.5 s on reference hardware |
| M2.7 | Model download and verification (SHA-256 pinned, packaged separately) | Install works offline from the package |

### M3: Desktop integration (mostly done)

Done: `facegate-pam` enable/disable script; verified on the KDE lock screen (`kde`) and through the Plasma Login Manager PAM stack (`plasmalogin`); **Face Unlock** app (`facegate-settings`) with live preview, progress ring and guided head movement, like Windows Hello and Face ID; self-enrolment through polkit; PAM prompt messages (M3.3); attempt time cut by tracking and dropping warm-up frames. Open: distro PAM profiles, wider compatibility testing, socket activation.

| ID | Deliverable | Acceptance criteria |
|---|---|---|
| M3.1 | Packaged PAM configuration: Debian `pam-auth-update` profile, Fedora `authselect` feature, Arch docs | Install and uninstall leave PAM consistent |
| M3.2 | Tested with sudo, polkit, GDM, SDDM, LightDM, swaylock, hyprlock, KDE lock screen | Compatibility matrix in [HARDWARE.md](HARDWARE.md) |
| M3.3 | User feedback through PAM conversation messages ("Looking for face…") | Shown in terminal and GDM — **done** (verified in sudo and the KDE lock screen) |
| M3.4 | Lid-closed, external-monitor and suspend/resume handling | No hangs; quick fall-through |
| M3.5 | Socket activation (`facegated.socket`) to save idle memory | Daemon idles out after 60 s |

### M4: Security hardening

| ID | Deliverable | Acceptance criteria |
|---|---|---|
| M4.1 | IR liveness: skin reflectance, screen and photo rejection, emitter on/off frame differencing | Rejects printed photo, phone screen and laptop screen attacks in the PAD test set. *Emitter on/off differencing done in v0.2 (screens, replays); printed photos still open.* |
| M4.2 | Per-user lockout and rate limiting in the daemon | Enforced across daemon restarts |
| M4.3 | Template encryption at rest via TPM2 or `systemd-creds` | Copied template files are useless on another machine |
| M4.4 | Audit logging (journald with structured fields) | Each attempt logged without biometric data |
| M4.5 | Fuzzing of the IPC parser and config loader (`cargo-fuzz`, OSS-Fuzz application) | 24 h fuzz runs with no crashes |
| M4.6 | External security review of the PAM module, daemon and liveness | Findings fixed or accepted in writing |

### M5: Packaging and release engineering

| ID | Deliverable | Acceptance criteria |
|---|---|---|
| M5.1 | `.deb` (cargo-deb), `.rpm` (cargo-generate-rpm), Arch `PKGBUILD`, Nix flake | Install, enrol and authenticate on each distro in CI VMs. *Arch `PKGBUILD` done in v0.2.* |
| M5.2 | Signed releases (Sigstore/cosign), SBOM (CycloneDX), SLSA provenance | Verifiable from the release page. *Sigstore-signed build-provenance attestations done in v0.2; SBOM open.* |
| M5.3 | Reproducible builds | Two independent builds match bit for bit |
| M5.4 | Fedora COPR and Ubuntu PPA | Users can update through their package manager |

### M6: 1.0 general availability

* All M1 to M5 acceptance criteria met.
* ≥ 25 verified entries in the hardware database.
* Documentation reviewed. Every document in [INDEX.md](INDEX.md) at revision ≥ 1.x with status *Approved*.
* Supported versions and LTS policy published in [SECURITY.md](../SECURITY.md).

## 7. Timeline (indicative)

| Milestone | Target | Depends on |
|---|---|---|
| M0 Foundation | 2026-12 | none |
| M1 Hardware | 2027-02 | M0 |
| M2 Recognition | 2027-04 | M1.1 |
| M3 Integration | 2027-06 | M2 |
| M4 Hardening | 2027-08 | M2; can overlap M3 |
| M5 Packaging | 2027-09 | M3 |
| M6 1.0 GA | 2027-10 | all |

## 8. Risks

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | Spoofing with photos or screens on RGB-only cameras | High | High | Tier C is off by default and labelled insecure; liveness is required for Tiers A and B |
| R2 | Pretrained face models with non-commercial licences | Medium | High | Licence gate in ADR-0003; only permissive weights; cargo-deny covers code, and a model manifest covers weights |
| R3 | Emitter discovery writes a bad control value to a camera | Low | Medium | Read and save the current value first and restore it on failure; only write `SET_CUR` values within GET_MIN/GET_MAX; require user confirmation |
| R4 | Hanging the login path (camera stuck, daemon down) | Medium | High | PAM timeout plus 2 s margin, fall-through codes, socket timeouts, `catch_unwind` |
| R5 | PAM misconfiguration locks users out | Low | High | Only `sufficient` is supported; packaged profiles; uninstall restores the original config |
| R6 | Bias or poor accuracy for some demographics or lighting | Medium | Medium | IR imaging reduces lighting dependence; evaluate on diverse sets and publish FAR/FRR per subgroup |
| R7 | Biometric privacy laws (GDPR Art. 9, BIPA) for deployers | Medium | Medium | Local-only processing, no snapshots by default, encryption at rest, [PRIVACY.md](PRIVACY.md) guidance |
| R8 | Single maintainer (bus factor 1) | High | Medium | [GOVERNANCE.md](../GOVERNANCE.md) maintainer ladder; recruit co-maintainers before 1.0 |

## 9. Quality gates

Every pull request must pass the CI workflow and get CODEOWNERS approval.
Changes to `crates/pam-facegate`, `crates/facegated`, the IPC protocol or
liveness also need a threat-model check (PR template checkbox). Releases follow
[dev/RELEASE_PROCESS.md](dev/RELEASE_PROCESS.md).

## 10. Success metrics

| Metric | Target at 1.0 |
|---|---|
| False accept rate (Tier A, default threshold) | ≤ 1 : 50 000 |
| False reject rate (Tier A, enrolled user, normal light) | ≤ 3% per attempt |
| Authentication latency p95 | < 1.5 s |
| PAM module size | < 1 MiB, no runtime deps beyond libc/libpam |
| Verified hardware entries | ≥ 25 |
