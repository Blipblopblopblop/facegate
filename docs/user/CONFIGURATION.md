# Configuration Reference

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-002 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

File: `/etc/facegate/facegate.toml`. All keys are optional. Unknown keys are
rejected so that typos are not silently ignored. Validate with
`facegate check-config`. The annotated default file is
[`packaging/config/facegate.toml`](../../packaging/config/facegate.toml).

| Key | Type | Default | Description |
|---|---|---|---|
| `core.enabled` | bool | `true` | Master switch; `false` makes the PAM module return `PAM_IGNORE` |
| `core.timeout_secs` | int 1–30 | `4` | Maximum time for one attempt |
| `core.deny_remote` | bool | `true` | Refuse sessions with a remote host (SSH) |
| `camera.device` | path | auto | Force a device such as `/dev/video2` |
| `camera.policy` | `ir-only` \| `allow-rgb` | `ir-only` | `allow-rgb` enables Tier C (spoofable) |
| `camera.enable_emitter` | bool | `true` | Apply the emitter configuration before capture |
| `camera.warmup_frames` | int | `5` | Frames discarded while exposure settles |
| `recognition.threshold` | float 0–1 | `0.55` | Minimum cosine similarity; higher is stricter |
| `recognition.required_matches` | int ≥ 1 | `2` | Consecutive matching frames needed |
| `security.require_liveness` | bool | `true` | Require the liveness check to pass |
| `security.lockout_after` | int | `5` | Failures before face auth is locked for the user |
| `security.lockout_secs` | int | `300` | Lockout duration |
| `privacy.snapshot_failures` | bool | `false` | Store images of failed attempts (biometric data) |

The default threshold will be recalibrated once the embedding model is chosen
in M2.
