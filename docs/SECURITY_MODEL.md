# Security Model and Hardware Tiers

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-SEC-001 | 1.1 | Approved | @Blipblopblopblop | 2026-12-08 |

## 1. Position

Face authentication is **convenience authentication**. It is weaker than a
strong password. It can be defeated by an identical twin, by some masks, and
by anyone who can hold the device up to your face while you sleep. Facegate's
job is to make it as hard to fool as the hardware allows and to say clearly
what each setup can and cannot protect against.

Facegate therefore:

* is only ever configured as `sufficient` and never replaces the password;
* refuses remote sessions by default (`core.deny_remote`);
* is not suitable for disk-encryption unlock or for high-assurance environments
  that need certified biometric devices (ISO/IEC 30107-3 PAD level 2 or higher).

## 2. Current limitations (v0.x)

* **No liveness check yet (M4).** Facegate currently relies on IR imaging alone. Phone and laptop screens emit almost no near-IR, so they appear black to the IR camera and are rejected. **A printed photo or a mask can still be lit by the IR emitter and may be accepted.** Treat v0.x as Tier B even on Tier A hardware.
* Lockout counters are held in daemon memory and reset when the daemon restarts.
* Templates are not yet encrypted at rest (M4). They are readable only by root.

## 3. Hardware tiers

| Tier | Hardware | Liveness | Default | Resists |
|---|---|---|---|---|
| **A** | IR camera **with** emitter control (Windows Hello class) | IR reflectance + emitter on/off differencing | ✅ allowed | Printed photos, phone and laptop screens, video replay |
| **B** | IR camera, emitter always on or not controllable | IR reflectance | ✅ allowed | Printed photos (mostly), screens (screens emit almost no IR) |
| **C** | RGB webcam only | Weak (motion/blink challenge) | ❌ off; `camera.policy = "allow-rgb"` | Casual attempts only. **A photo of you may unlock it.** |

Planned (M3): the CLI and logs show the active tier, and `facegate doctor` warns
when Tier C is enabled.

## 4. Security properties

| ID | Property | How |
|---|---|---|
| SP-1 | Fail safe: errors never grant access and never lock users out | Only `Success` maps to `PAM_SUCCESS`; everything else falls through |
| SP-2 | No cross-user probing; no self-enrolment by an attacker with an unlocked session | `SO_PEERCRED`: non-root callers may only authenticate, list or remove their own account; enrolment requires root |
| SP-3 | Bounded login delay | Daemon attempt timeout plus 2 s IPC timeout in the PAM module |
| SP-4 | Minimal privileged attack surface | PAM module has no camera, model or parser code beyond 64 KiB JSON lines |
| SP-5 | Templates are protected | 0600 root, state dir 0700; TPM2 or systemd-creds encryption from M4 |
| SP-6 | Brute-force limits | Per-user lockout after `security.lockout_after` failures (in memory; persistent in M4) |
| SP-7 | Daemon containment | systemd sandbox: no network, read-only system, no capabilities, syscall filter |
| SP-8 | Supply-chain hygiene | cargo-deny (licences, advisories, sources), Dependabot, Scorecard, signed releases (M5) |

## 5. Recommended deployments

| Use | Recommendation |
|---|---|
| Screen unlock | ✅ Tier A or B |
| `sudo` | ✅ Tier A; Tier B acceptable; never Tier C |
| Login at boot (GDM/SDDM) | ✅ Tier A or B. The keyring still needs your password unless you configure it otherwise. |
| SSH | ❌ blocked by default |
| LUKS / disk unlock | ❌ not supported |
