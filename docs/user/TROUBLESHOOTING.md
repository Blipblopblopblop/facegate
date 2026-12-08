# Troubleshooting

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-003 | 1.0 | Draft | @Blipblopblopblop | 2026-12-08 |

Start with `facegate doctor`. It checks cameras, configuration, the daemon
and the PAM module installation.

| Symptom | Likely cause | Fix |
|---|---|---|
| `daemon: … No such file or directory` | `facegated` not running | `sudo systemctl enable --now facegated`; `journalctl -u facegated -b` |
| Password prompt appears immediately | Not enrolled, disabled, remote session, or daemon down. By design, everything falls through. | `facegate doctor`; check `core.enabled` |
| No IR camera listed | Camera only exposes RGB, or the IR node has an unusual name | `facegate devices --json`; file a hardware report |
| IR image is black | Emitter is off | `facegate emitter configure` (M1); check `hardware/devices.toml` |
| `denied: caller may only authenticate itself` | A non-root program asked about another user | Expected security behaviour |
| Locked out of sudo | Broken PAM line (`required` instead of `sufficient`) | Boot to a root shell or use `pkexec`; fix `/etc/pam.d/sudo` |

Set `FACEGATE_LOG=debug` in a systemd drop-in for verbose daemon logs:

```sh
sudo systemctl edit facegated    # add: [Service]  Environment=FACEGATE_LOG=debug
```
