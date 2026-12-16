# ADR-0007: On-screen scan overlay driven by daemon events

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-ADR-0007 | 1.1 | Accepted | @Blipblopblopblop | 2026-12-16 |

## Context

Users could not tell when the camera was looking for them. PAM can only pass
text ("Looking for your face…") to the program that runs the PAM stack, and
each program shows that text differently or not at all. `facegate enroll` run
in a terminal showed only a text progress bar, with no camera preview. Users
asked for a Face ID style animation everywhere face authentication runs,
including the Plasma login screen.

The code that knows what is happening (the daemon) cannot draw anything. The
programs that can draw (greeters, lock screens, terminals) each run a
different UI, often as a different user (`sudo facegate enroll` runs as root).

## Decision

* The daemon publishes activity as `Event`s on a new streaming IPC request,
  `watch`: authentication started, face in view or not, outcome; enrolment
  started, progress (with preview), finished.
* A small session agent, `facegate-overlay` (Qt Quick through cxx-qt, as in
  ADR-0006), subscribes and draws Wayland **layer-shell** surfaces on the
  overlay layer. They take no keyboard focus and have an empty input region,
  so they never get in the way of typing a password.
* It runs as a systemd **user** service, wanted by `graphical-session.target`
  (desktop sessions) and `plasma-login-wayland.target` (the Plasma Login
  Manager greeter session, which runs as the `plasmalogin` account under its
  own KWin).
* The daemon filters events per subscriber: an account sees its own events,
  root sees all, and accounts listed in `ui.greeter_users` see every
  account's **authentication** events but never enrolment events or images.
* Enrolment requests that ask for previews (the settings app draws its own
  UI) are marked `client_ui`, and the overlay stays hidden for them.

## Consequences

* One implementation covers sudo, polkit, the settings app's test, the login
  screen and terminal enrolment, independent of what each program does with
  PAM text.
* Greeter accounts learn which account is authenticating and its outcome. The
  login screen already shows the account list, so this adds little.
* The KDE lock screen (kscreenlocker) hides all other surfaces while locked,
  so the overlay is not visible there. The lock screen instead uses its own
  built-in "Face" method (PAM service `kde-face`), which shows progress in
  its own UI and retries without Enter.
* Compositors without layer-shell (GNOME) show the overlay as a normal
  window or not at all; only KDE Plasma is supported for now.
* Each subscriber costs one daemon thread; subscriptions are capped at four
  per uid.

## Alternatives considered

* **Patching greeter themes (QML) to talk to the daemon.** Plasma Login
  Manager compiles its greeter UI in; SDDM themes vary. Fragile and per-theme.
* **Spawning a window from the PAM module.** The PAM module runs inside
  privileged processes without access to the user's display; drawing from
  there breaks ADR-0002's thin-module rule.
* **D-Bus signals.** The daemon is sandboxed without a bus connection for
  this, and per-subscriber filtering on the system bus would need policy
  files; the existing socket already authenticates peers with `SO_PEERCRED`.
