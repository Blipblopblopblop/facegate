# Architecture

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-ARC-001 | 1.6 | Approved | @Blipblopblopblop | 2026-12-17 |

## 1. Components

```text
┌──────────────────────── user space, any caller ────────────────────────┐
│ sudo · login · GDM · SDDM · LightDM · polkit · swaylock · hyprlock      │
│                │ libpam                                                 │
│        ┌───────▼────────┐          ┌──────────────┐                    │
│        │ pam_facegate.so│          │ facegate CLI │                    │
│        └───────┬────────┘          └──────┬───────┘                    │
└────────────────┼──────────────────────────┼────────────────────────────┘
                 │ /run/facegate/facegated.sock (JSON lines, SO_PEERCRED)
┌────────────────▼──────────────────────────▼────────────────────────────┐
│ facegated  (systemd service, sandboxed, no network)                     │
│  ├─ facegate-core     config · IPC · template store · matching          │
│  ├─ facegate-camera   V4L2 discovery and capture                        │
│  ├─ facegate-emitter  UVC extension-unit IR emitter control             │
│  └─ facegate-vision   detect → align → embed → liveness (ONNX Runtime)  │
│            │                                   │                        │
│     /dev/videoN                     /var/lib/facegate/models/*.json     │
└─────────────────────────────────────────────────────────────────────────┘
```

| Crate | Kind | Responsibility |
|---|---|---|
| `facegate-core` | lib | Configuration, IPC protocol, embeddings and matching, template store |
| `facegate-camera` | lib | Find cameras, classify IR vs RGB, capture frames |
| `facegate-emitter` | lib | `UVCIOC_CTRL_QUERY` wrapper; apply and discover emitter controls |
| `facegate-vision` | lib | YuNet detection, alignment, SFace embedding on tract (ADR-0005) |
| `facegated` | bin | Daemon: owns camera and templates, authorises callers, runs attempts |
| `pam-facegate` | cdylib | `pam_facegate.so`: asks the daemon and maps answers to PAM codes |
| `facegate-cli` | bin | `facegate`: enrolment, diagnostics, emitter tools |
| `facegate-settings` | bin | "Face Unlock" setup app (ADR-0006) |
| `facegate-overlay` | bin | Session agent drawing the face scan and enrolment progress on screen, also on the login screen (ADR-0007) |

## 2. Why a daemon plus a thin PAM module

PAM modules are loaded into many different processes. Some run as root, some
as the user, some are long-lived (display managers) and some are sandboxed. Running
ONNX Runtime and camera code inside every one of them, the way Howdy does with
Python, causes slow starts, library conflicts and a large attack surface in
privileged processes. Facegate's PAM module only:

1. Reads the config and returns `PAM_IGNORE` if disabled.
2. Returns `PAM_AUTHINFO_UNAVAIL` for remote sessions (`PAM_RHOST` set).
3. Sends `Authenticate { user, service }` to the daemon with a timeout.
4. Maps the answer: `Success` → `PAM_SUCCESS`, `Failure` → `PAM_AUTH_ERR`, anything else → `PAM_AUTHINFO_UNAVAIL`.
5. Catches panics so they never unwind into C.

See [ADR-0002](adr/0002-daemon-and-thin-pam-module.md).

## 3. IPC protocol

* Transport: Unix stream socket `/run/facegate/facegated.sock`, mode 0666.
* Framing: one JSON object per line, at most 256 KiB. `enroll` streams
  `progress` messages before its final response; `watch` streams `event`
  messages for as long as the client stays connected; every other request has
  exactly one response. A client that closes the socket cancels enrolment.
* Authorisation: the daemon reads the caller's pid and uid with `SO_PEERCRED`.
  uid 0 may ask about any user. Any other uid may only ask about its own login
  name. This lets unprivileged screen lockers work without letting user A probe
  user B. Enrolling one's own face additionally needs polkit authorisation for
  `io.github.blipblopblopblop.facegate.enroll` (`auth_self`): the daemon calls
  `CheckAuthorization` with the caller as a `unix-process` subject (pid + start
  time), and the session's polkit agent asks for the user's password.
* Versioning: `Ping` returns `protocol`. Incompatible changes bump
  `PROTOCOL_VERSION`.

| Request | Responses |
|---|---|
| `{"type":"ping"}` | `pong` |
| `{"type":"authenticate","user":"…","service":"…"}` (root or self) | `success`, `failure`, `not_enrolled`, `unavailable`, `denied` |
| `{"type":"enroll","user":"…","label":"…","preview":true}` (root, or self + polkit) | `progress`… then `enrolled`, `error`, `unavailable`, `denied` |
| `{"type":"list","user":"…"}` (root or self) | `faces`, `denied` |
| `{"type":"remove","user":"…","id":null}` (root or self) | `removed`, `error`, `denied` |
| `{"type":"password_confirmed","user":"…"}` (root or self; sent by the PAM module from `pam_setcred` when the password, not the face, authenticated) | `done` |
| `{"type":"wallet_secret","user":"…"}` (root, or self + polkit `…facegate.wallet`, password only) | `secret`, `unavailable` (no template key), `error`, `denied` |
| `{"type":"watch"}` (anyone, filtered) | `event`… (keepalive every 20 s), or `denied` past 4 subscriptions per uid |

`event` kinds: `auth_started`, `auth_face` (face in view or not),
`auth_finished` (`success` / `failure` / `unavailable` plus a short message),
`enroll_started` (`client_ui`: the client draws its own progress),
`enroll_progress` (with preview image), `enroll_finished`, `keepalive`. A
subscriber receives events about its own account; root receives all; accounts
in `ui.greeter_users` receive every account's `auth_*` events but no
enrolment events. See [ADR-0007](adr/0007-on-screen-overlay.md).

### Touch ID style rules

The daemon keeps, in memory, when each user last authenticated *without* the
face. `pam_setcred` (called by sudo, login managers and the lock screen after
every success) is where the PAM module learns that; the module marks its PAM
handle when the face succeeded, so only other successes are reported. Stacks
that do not use the face (login screens) get an `optional pam_facegate.so
report_only` line from `facegate-pam` for this. Face authentication answers
`unavailable` until a password has been reported since the daemon started,
when the last one is older than `security.password_interval_hours`, and during
a lockout (which a password also ends).

The KDE lock screen's hands-free Face method runs the dedicated stack
`kde-face` (`auth required pam_facegate.so noninteractive`); the lock screen
retries it every second while its UI is visible, so `noninteractive` makes
each attempt last at least 2.5 s.

### KWallet

`pam_kwallet5` keeps the typed password (the text) in the PAM handle as
`kwallet5_key`; its session hook derives the wallet key from it
(PBKDF2-HMAC-SHA512, 50 000 rounds, 56 bytes, salt
`~/.local/share/kwalletd/kdewallet.salt`) and starts `ksecretd` with it. After a
face login there is none. `facegate-pam wallet-enable` puts
`-session optional pam_facegate.so kwallet` just before that hook in login
stacks: the module asks the daemon (as root) for the user's wallet secret and
stores it under that name, for face and password logins alike. The examples
`pamtest` and `pam_kwallet_probe` check this through the real libpam.
The wallet secret is 32 random bytes per user, created on first request and
stored sealed with the template key (`/var/lib/facegate/wallets/<user>.sealed`).
The module only stores the key if it actually opens the wallet file, so a
wallet whose password was not changed keeps opening with the typed password.

`facegate wallet-setup` makes the secret the wallet's password without
KWallet's dialog (which cannot take a key from a program): it checks the
current password against the file, locks the wallet through the Secret Service
(`ksecretd` saves it), stops `ksecretd`, re-encrypts the file
(`facegate_core::kwallet::rekey`; only the Blowfish-CBC part depends on the key)
and starts `ksecretd --pam-login` with the new key as pam_kwallet5 does, then
enables the line. kwallet's SHA-1 checksum inside the file is SHA-1 with
byte-reversed 32-bit words on little-endian machines (a forced "big endian"
define in `sha1.cc`); the module reproduces it and is tested against a wallet
written by ksecretd 6.32. `wallet-undo` goes back to the login password.

### On-screen overlay

`facegate-overlay` is a systemd user service in desktop sessions
(`graphical-session.target`) and in the Plasma Login Manager greeter session
(`plasma-login-wayland.target`, account `plasmalogin`). It subscribes with
`watch` and draws two Wayland layer-shell surfaces on the overlay layer, with
no keyboard focus and an empty input region: a top-centre indicator during
authentication and a centred panel with live preview during enrolment from a
client without its own UI (`facegate enroll`).

## 4. Authentication sequence

```text
PAM          facegated                camera/emitter           vision
 │ authenticate ─►│
 │                │ check peer, lockout, enrolment
 │                │ open device, apply emitter ─►│
 │                │ discard warm-up frames ◄─────│
 │                │ loop until timeout:
 │                │   frame ◄────────────────────│
 │                │   skip dark frames (emitter strobes)
│                │   detect, align, embed (liveness: M4) ─────────────►│
 │                │   match vs templates (cosine ≥ threshold)
 │                │   N consecutive matches ⇒ success
 │                │ close device (always)
 │◄── response ───│ log attempt (no biometric data)
```

## 5. Data at rest

| Path | Content | Mode | Notes |
|---|---|---|---|
| `/etc/facegate/facegate.toml` | Configuration | 0644 | Optional; defaults are safe |
| `/etc/facegate/emitters/*.toml` | Emitter controls per camera | 0644 | M1 |
| `/var/lib/facegate/models/<user>.json` | Embeddings (biometric templates) | 0600, dir 0700 | XChaCha20-Poly1305 with the user name as associated data, when the key exists |
| `/var/lib/facegate/wallets/<user>.sealed` | KWallet secret, sealed with the template key | 0600, dir 0700 | Only with `facegate wallet-setup` |
| `/etc/credstore.encrypted/facegate.template-key` | Template key (systemd credential, TPM2 + host key) | 0600 | `facegate-keygen`; decrypted by systemd into the service (`ImportCredential=`) |
| `/usr/share/facegate/models/*.onnx` | Detector and embedder weights | 0644 | SHA-256 pinned |

No images are stored unless `privacy.snapshot_failures = true`.

## 6. Security boundaries

The daemon runs under systemd with `PrivateNetwork`, `ProtectSystem=strict`,
`ProtectHome`, an empty capability set, `RestrictAddressFamilies=AF_UNIX`, a
system-call filter, and access to video devices only (see
[`packaging/systemd/facegated.service`](../packaging/systemd/facegated.service)).
The full analysis is in [THREAT_MODEL.md](THREAT_MODEL.md).
