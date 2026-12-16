# Installation

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-001 | 1.6 | Approved | @Blipblopblopblop | 2026-12-17 |

> **Status:** v0.2 works end to end on verified hardware (see
> [HARDWARE.md](../HARDWARE.md)). It rejects screens and video replays, but a
> printed photo may still be accepted (see
> [SECURITY_MODEL.md](../SECURITY_MODEL.md#2-current-limitations-v0x)). Your
> password always keeps working.

## 1. Install

### Arch Linux / CachyOS (package)

```sh
git clone https://github.com/Blipblopblopblop/facegate && cd facegate/packaging/arch
makepkg -si             # builds the tagged release, verifies the models, installs, starts facegated
```

Release downloads (`PKGBUILD`, binary tarball) carry build-provenance
attestations: `gh attestation verify <file> --repo Blipblopblopblop/facegate`.

### Any distribution (from source)

| Distro | Build dependencies |
|---|---|
| Arch / CachyOS | `sudo pacman -S rustup just clang pam qt6-base qt6-declarative kirigami kirigami-addons qqc2-desktop-style` |
| Fedora | `sudo dnf install rustup just clang-devel pam-devel qt6-qtbase-devel qt6-qtdeclarative-devel kf6-kirigami kf6-kirigami-addons kf6-qqc2-desktop-style` |
| Debian / Ubuntu | `sudo apt install rustup just libclang-dev libpam0g-dev qt6-base-dev qt6-declarative-dev qmake6 qml6-module-org-kde-kirigami qml6-module-org-kde-kirigamiaddons-formcard qml6-module-org-kde-desktop` |

```sh
rustup default stable
git clone https://github.com/Blipblopblopblop/facegate && cd facegate
just build              # downloads + verifies the models, builds release binaries
sudo just install       # binaries, PAM module, models, service, config, polkit policy, app entry
sudo systemctl enable --now facegated
facegate doctor
```

On Debian and Ubuntu the PAM module directory is
`/usr/lib/x86_64-linux-gnu/security/`. Adjust the path in the `justfile`.

## 2. Check the camera

```sh
facegate devices        # an "IR" line with format GREY is what you want
```

If the IR image is dark, the emitter needs switching on. Cameras in
`hardware/devices.toml` are handled automatically. For others, sit in front of
the camera and run:

```sh
sudo facegate emitter-configure     # tries the camera's controls, saves the one that lights your face
```

See [HARDWARE.md §3](../HARDWARE.md#3-find-your-camera) if that finds nothing.

## 3. Set up your face

Open **Face Unlock** from the application menu (or run `facegate-settings`)
and press **Set up face unlock**. Confirm your password, then follow the
prompts: look straight at the camera, then slowly move your head in a small
circle until the ring is full. Use **Try it** to check, and
**Add another look** for glasses or a hat.

From a terminal:

```sh
facegate enroll                 # asks for your password (polkit), shows a progress bar
facegate test                   # should print "Recognised (similarity 0.9…)"
facegate list
```

Enrolment always asks for the account's own password, so nobody at your
unlocked session can add their face to your account. When you enrol from a
terminal, a panel with the camera picture and progress ring also appears in
the middle of the screen (press Ctrl+C in the terminal to cancel).

## 4. Turn it on for logins

In **Face Unlock** (also in System Settings → Security & Privacy), tick where
to use it (lock screen, login screen, system prompts, sudo); it asks for an
administrator password. Or from a terminal:

```sh
sudo facegate-pam enable kde kde-face   # KDE lock screen (password field + hands-free Face method)
sudo facegate-pam enable plasmalogin    # Plasma Login Manager (Plasma 6.8+)
sudo facegate-pam enable sddm           # SDDM
sudo facegate-pam enable polkit-1       # administrator dialogs (polkit)
sudo facegate-pam enable sudo           # sudo
facegate-pam status
```

For the hands-free lock screen, the app also turns on the lock screen's Face
method for you; from a terminal:

```sh
kwriteconfig6 --file kscreenlockerrc --group Authenticators --key Face --type bool true
kwriteconfig6 --file ~/.local/state/kscreenlockerrc --group Greeter --key Authenticator Face
```

**Lock screen:** just look at it. It unlocks as soon as it recognises you, no
key needed; the buttons under the clock switch between Face and Password.

**Login screen:** pick your account, look at the camera and press **Enter
with the password field empty**. "Looking for your face…" appears; if your
face isn't recognised within about 4 seconds, type your password as usual.

**Like Touch ID, the password is needed:** after every restart (once), after
48 hours without it, and after 5 failed face attempts. Until then the prompt
says so. Adding a face always asks for the password, never the face.

Applications and scripts can ask "is it you?" with `facegate verify` (face or
password through the normal system dialog; exit status 0 when confirmed).

Face templates are encrypted with a key sealed to the computer's TPM
(`facegate-keygen`, run by the installer).

While the camera looks for you, a Face ID style indicator appears at the top
of the screen: on the login screen, for `sudo`, for polkit prompts and in the
Face Unlock app. It turns green with a check mark when you are recognised and
shakes red when you are not. It is the `facegate-overlay` user service; turn
it off with `systemctl --user mask facegate-overlay` (and for the login
screen, remove `plasmalogin` from `ui.greeter_users`). The KDE **lock
screen** shows its own Face progress instead (Plasma hides other windows there).

**KWallet** normally opens with your login password, so after a face login it
asks for it once. To make it open by itself, like the Mac keychain:

```sh
facegate wallet-setup     # asks for your password (polkit) and your current wallet password
```

Your wallet's password becomes a random key that Facegate keeps sealed to this
computer's TPM; at every login (face or password) Facegate gives it to KWallet.
The wallet is re-encrypted in place (the old file is kept next to it as
`kdewallet.kwl.facegate-backup-<time>`, still opened by the old password: delete
it once all is well) and reopened straight away, without a prompt.
`facegate wallet-secret` shows the key (keep a copy: if the TPM is cleared or
the disk moves to another computer, you need it to open the wallet), and
`facegate wallet-undo` goes back. GNOME Keyring is not covered.

`facegate-pam disable <service>` undoes the change exactly. Keep a root shell
open the first time you edit PAM.

## 5. Uninstall

Package: `sudo pacman -R facegate` (removes the PAM lines first). From source:

```sh
for s in $(facegate-pam status | sed -n 's/^enabled: //p'); do sudo facegate-pam disable "$s"; done
sudo systemctl disable --now facegated
sudo rm /usr/bin/facegate /usr/bin/facegated /usr/bin/facegate-pam /usr/bin/facegate-settings \
        /usr/lib/security/pam_facegate.so /usr/lib/systemd/system/facegated.service \
        /usr/share/polkit-1/actions/io.github.blipblopblopblop.facegate.policy \
        /usr/share/applications/io.github.blipblopblopblop.facegate.settings.desktop
sudo rm -r /usr/share/facegate /etc/facegate /var/lib/facegate     # deletes enrolled faces
```
