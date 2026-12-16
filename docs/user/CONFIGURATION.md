# Configuration Reference

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-002 | 1.5 | Approved | @Blipblopblopblop | 2026-12-17 |

File: `/etc/facegate/facegate.toml`. All keys are optional. Unknown keys are
rejected so that typos are not silently ignored. Validate with
`facegate check-config`. The annotated default file is
[`packaging/config/facegate.toml`](../../packaging/config/facegate.toml).

| Key | Type | Default | Description |
|---|---|---|---|
| `core.enabled` | bool | `true` | Master switch; `false` makes the PAM module return `PAM_IGNORE` |
| `core.show_messages` | bool | `true` | Show "Looking for your face…" and the result through PAM (login/lock screens, sudo) |
| `core.timeout_secs` | int 1–30 | `4` | Maximum time for one attempt |
| `core.deny_remote` | bool | `true` | Refuse sessions with a remote host (SSH) |
| `camera.device` | path | auto | Force a device such as `/dev/video2` |
| `camera.policy` | `ir-only` \| `allow-rgb` | `ir-only` | `allow-rgb` enables Tier C (spoofable) |
| `camera.enable_emitter` | bool | `true` | Apply the emitter configurations before capture |
| `camera.emitter_dir` | path | `/etc/facegate/emitters` | Emitter configs (`usb_id` and/or `device`, `unit`, `selector`, `control`). Cameras in the built-in hardware database need none |
| `camera.warmup_frames` | int | `0` | Frames discarded after the stream starts (most IR cameras need none) |
| `recognition.model_dir` | path | `/usr/share/facegate/models` | ONNX models |
| `recognition.threshold` | float 0–1 | `0.5` | Minimum cosine similarity; higher is stricter. Enrolled users typically score 0.6–0.97 and other people about 0.1–0.3 |
| `recognition.required_matches` | int ≥ 1 | `2` | Consecutive matching frames needed |
| `security.require_liveness` | bool | `true` | Require the strobe liveness check (face lit by the camera's own IR emitter). Cameras that do not strobe are refused; `false` allows them with IR imaging only |
| `security.lockout_after` | int | `5` | Failures before face auth is locked for the user |
| `security.lockout_secs` | int | `300` | Lockout duration; typing the password also ends it |
| `security.password_after_boot` | bool | `true` | After the computer starts, face unlock stays off for each user until they type their password once, like Touch ID. Restarting the daemon (an update) does not count: the times are kept in `/run/facegate/passwords.json` |
| `security.password_interval_hours` | int | `48` | Require the password again after this many hours without it; `0` disables |
| `privacy.snapshot_failures` | bool | `false` | Store images of failed attempts (biometric data) |
| `ui.greeter_users` | list of strings | `["plasmalogin", "sddm", "gdm", "lightdm"]` | Login-screen accounts whose on-screen overlay sees every account's face scan state (never images). Empty hides the overlay on login screens |

The default threshold will be recalibrated once FAR/FRR evaluation is done (M2.4).
