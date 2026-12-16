# Security Model and Hardware Tiers

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-SEC-001 | 2.2 | Approved | @Blipblopblopblop | 2026-12-16 |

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

* **Strobe liveness only.** Most Windows Hello cameras fire their IR emitter on every other frame. Facegate compares each lit frame with the unlit frame before it and requires the face region to brighten strongly (≥ 25 grey levels and ≥ 2× the background change + 10). Measured on the reference camera: real face +120–140, background +17–19. This rejects phone and monitor screens (no IR, or self-lit so they do not follow the strobe) and anything not physically in front of the camera.
* **A printed photo or a mask may still be accepted.** Paper is lit by the emitter like skin is, so it passes the strobe check. Defending against it needs a trained IR presentation-attack model, which Facegate does not have yet (M4). An eye-glint (corneal reflection) cue was tried and rejected: at 640×360 the skin highlights saturate at 255 and drown the glints.
* Cameras whose emitter does not strobe cannot pass the check; with `security.require_liveness = true` (default) they are refused with an explicit message. Setting it to `false` accepts them with IR imaging alone (Tier B).
* Lockout counters and the "password used" times live in daemon memory. A
  daemon restart clears both, which is safe: after a restart the password is
  required anyway (`security.password_after_boot`).
* The "password used" report comes from the PAM module running as the user
  (lock screen) or root. A process already running as the user can send it
  too, so the 48-hour rule only stops attackers without access to the session
  (the case it is meant for: a stolen, locked laptop and a photo).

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
| SP-2 | No cross-user probing; no enrolment by someone at an unlocked session without the password | `SO_PEERCRED`: non-root callers may only act on their own account; enrolling needs root or polkit `auth_self` (the account's own password, re-asked every time) |
| SP-3 | Bounded login delay | Daemon attempt timeout plus 2 s IPC timeout in the PAM module |
| SP-4 | Minimal privileged attack surface | PAM module has no camera, model or parser code beyond 256 KiB JSON lines |
| SP-5 | Templates are protected | 0600 root, state dir 0700; encrypted with XChaCha20-Poly1305 under a key sealed to the TPM2 (systemd credential, `facegate-keygen`), bound to the user name |
| SP-6 | Brute-force limits | Per-user lockout after `security.lockout_after` failures, ended by time or by typing the password; face off after every restart until the password is typed, and after 48 hours without it (Touch ID rules) |
| SP-6c | KWallet opens with a TPM-sealed key (opt-in, `facegate wallet-setup`) | Anyone who gets into the session by face also gets the wallet, as on a Mac; the key itself only leaves the daemon to root or after the password |
| SP-6b | Adding a face needs the password | While an enrolment authorisation is pending, the daemon refuses the face for that user's polkit prompt |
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
