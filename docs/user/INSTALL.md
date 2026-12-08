# Installation

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-001 | 1.1 | Approved | @Blipblopblopblop | 2026-12-08 |

> **Status:** v0.x works end to end on verified hardware (see
> [HARDWARE.md](../HARDWARE.md)), but it is not production-ready. There is no
> liveness check yet, so a printed photo might be accepted, and enrolment is
> command-line only. Your password always keeps working.

## 1. Build and install (from source)

| Distro | Build dependencies |
|---|---|
| Arch / CachyOS | `sudo pacman -S rustup just clang pam` |
| Fedora | `sudo dnf install rustup just clang-devel pam-devel` |
| Debian / Ubuntu | `sudo apt install rustup just libclang-dev libpam0g-dev` |

```sh
rustup default stable
git clone https://github.com/Blipblopblopblop/facegate && cd facegate
just build              # downloads + verifies the models, builds release binaries
sudo just install       # binaries, PAM module, models, service, default config, facegate-pam
sudo systemctl enable --now facegated
facegate doctor
```

On Debian and Ubuntu the PAM module directory is
`/usr/lib/x86_64-linux-gnu/security/`. Adjust the path in the `justfile`.

## 2. Check the camera

```sh
facegate devices        # an "IR" line with format GREY is what you want
```

If the IR image is dark, your emitter needs a control value. See
[HARDWARE.md §3](../HARDWARE.md#3-find-your-camera). Check
`hardware/devices.toml` first, because your camera may already be listed.

## 3. Enrol your face

Sit centred, look at the camera, and keep your hands away from your face:

```sh
sudo facegate enroll            # enrols the user who ran sudo
facegate test                   # should print "Recognised (similarity 0.9…)"
facegate list
```

Enrolling requires root, so nobody at your unlocked session can add their face
to your account. Run `sudo facegate enroll --label glasses` again to add
variations.

## 4. Turn it on for logins

```sh
sudo facegate-pam enable kde            # KDE lock screen
sudo facegate-pam enable plasmalogin    # Plasma Login Manager (Plasma 6.8+)
sudo facegate-pam enable sddm           # SDDM
sudo facegate-pam enable sudo           # sudo
facegate-pam status
```

**How to log in:** on the login or lock screen, look at the camera and press
**Enter with the password field empty**. If your face isn't recognised within
about 4 seconds, type your password as usual.

KWallet and GNOME Keyring are encrypted with your password, so after a face
login they will ask for it once.

`facegate-pam disable <service>` undoes the change exactly. Keep a root shell
open the first time you edit PAM.

## 5. Uninstall

```sh
for s in $(facegate-pam status | sed -n 's/^enabled: //p'); do sudo facegate-pam disable "$s"; done
sudo systemctl disable --now facegated
sudo rm /usr/bin/facegate /usr/bin/facegated /usr/bin/facegate-pam /usr/lib/security/pam_facegate.so \
        /usr/lib/systemd/system/facegated.service
sudo rm -r /usr/share/facegate /etc/facegate /var/lib/facegate     # deletes enrolled faces
```
