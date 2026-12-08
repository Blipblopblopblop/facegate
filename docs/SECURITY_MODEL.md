# Security Model and Hardware Tiers

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-SEC-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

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

## 2. Hardware tiers

| Tier | Hardware | Liveness | Default | Resists |
|---|---|---|---|---|
| **A** | IR camera **with** emitter control (Windows Hello class) | IR reflectance + emitter on/off differencing | ✅ allowed | Printed photos, phone and laptop screens, video replay |
| **B** | IR camera, emitter always on or not controllable | IR reflectance | ✅ allowed | Printed photos (mostly), screens (screens emit almost no IR) |
| **C** | RGB webcam only | Weak (motion/blink challenge) | ❌ off; `camera.policy = "allow-rgb"` | Casual attempts only. **A photo of you may unlock it.** |

The CLI and logs always show the active tier. `facegate doctor` warns when
Tier C is enabled.

## 3. Security properties

| ID | Property | How |
|---|---|---|
| SP-1 | Fail safe: errors never grant access and never lock users out | Only `Success` maps to `PAM_SUCCESS`; everything else falls through |
| SP-2 | No cross-user probing | `SO_PEERCRED`; non-root callers may only authenticate themselves |
| SP-3 | Bounded login delay | Daemon attempt timeout plus 2 s IPC timeout in the PAM module |
| SP-4 | Minimal privileged attack surface | PAM module has no camera, model or parser code beyond 64 KiB JSON lines |
| SP-5 | Templates are protected | 0600 root, state dir 0700; TPM2 or systemd-creds encryption from M4 |
| SP-6 | Brute-force limits | Per-user lockout after `security.lockout_after` failures (M4) |
| SP-7 | Daemon containment | systemd sandbox: no network, read-only system, no capabilities, syscall filter |
| SP-8 | Supply-chain hygiene | cargo-deny (licences, advisories, sources), Dependabot, Scorecard, signed releases (M5) |

## 4. Recommended deployments

| Use | Recommendation |
|---|---|
| Screen unlock | ✅ Tier A or B |
| `sudo` | ✅ Tier A; Tier B acceptable; never Tier C |
| Login at boot (GDM/SDDM) | ✅ Tier A or B. The keyring still needs your password unless you configure it otherwise. |
| SSH | ❌ blocked by default |
| LUKS / disk unlock | ❌ not supported |
