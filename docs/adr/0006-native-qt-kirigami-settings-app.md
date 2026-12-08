# ADR-0006: Native Qt/Kirigami settings app through cxx-qt

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-ADR-0006 | 1.0 | Accepted | @Blipblopblopblop | 2026-12-09 |

## Context

Facegate needs a graphical setup flow comparable to Windows Hello and Face ID:
live camera preview, guided head movement, progress, and switches for where
face unlock is used. A first version used `egui`. It worked, but it did not
follow the desktop theme, fonts or widgets, and users read it as an alpha
product. Enterprise desktops expect settings to look like the rest of the
system.

## Decision

Build the settings app ("Face Unlock", `facegate-settings`) with **Qt Quick +
Kirigami** (with Kirigami Addons' FormCard layout and the KDE desktop QML
style), and keep all logic in Rust through **cxx-qt** (KDAB, MIT/Apache-2.0).

* A single `FaceUnlockBackend` QObject exposes properties and invokables to
  QML; daemon calls run on worker threads and are queued back to the Qt
  thread with `CxxQtThread`.
* The UI is plain QML compiled into the binary as a static QML module.
* Privileged actions stay outside the app: enrolment is authorised by the
  daemon through polkit; PAM changes run `facegate-pam` through `pkexec`.

## Consequences

* Native look on KDE Plasma (Breeze, colour schemes, fonts, accessibility),
  and a reasonable look elsewhere through Kirigami's fallback style.
* Building the app needs Qt 6 development files (`qmake6`). The daemon, PAM
  module and CLI are unaffected and remain pure Rust.
* Qt (LGPL-3.0) is dynamically linked; Kirigami (LGPL) is loaded at run time.
  Facegate's own licence is unchanged.
* GNOME-specific styling (libadwaita) is out of scope; a GTK front end can be
  added later against the same IPC protocol.

## Alternatives considered

| Option | Why not |
|---|---|
| egui (first version) | Not native; does not follow the desktop theme |
| KDE System Settings module (KCM) | Needs a C++ plugin and KDE Frameworks build dependencies; possible later as a thin wrapper around the same QML |
| GTK4 / libadwaita (gtk-rs) | Native on GNOME, foreign on KDE, the primary target |
| Slint | Good Rust integration, but not the system widget style |
