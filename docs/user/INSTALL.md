# Installation

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-USR-001 | 1.0 | Draft (packages in M5) | @Blipblopblopblop | 2026-12-08 |

> **Status:** Facegate 0.1 is a developer preview. The PAM path and daemon
> work, but enrolment and recognition arrive in milestone M2. Installing now
> is safe, because every request falls through to your password, but it is
> only useful for development.

## From source

Requirements: Rust (via `rustup`), `just`, PAM development headers.

| Distro | Packages |
|---|---|
| Arch / CachyOS | `sudo pacman -S rustup just pam` |
| Fedora | `sudo dnf install rustup just pam-devel` |
| Debian / Ubuntu | `sudo apt install rustup just libpam0g-dev` |

```sh
git clone https://github.com/Blipblopblopblop/facegate
cd facegate
just check            # build, lint and test
sudo just install     # installs binaries, PAM module, service and default config
sudo systemctl enable --now facegated
facegate doctor
```

On Debian and Ubuntu the PAM module directory is
`/usr/lib/x86_64-linux-gnu/security/`; adjust the `install` path or symlink.

## Enable for a PAM service

Add this line **above** the existing auth lines, for example in `/etc/pam.d/sudo`:

```text
auth  sufficient  pam_facegate.so
```

Keep a root shell open while testing PAM changes.

* **Debian/Ubuntu:** a `pam-auth-update` profile ships with the `.deb` (M5).
* **Fedora:** an `authselect` feature ships with the `.rpm` (M5).
* **Arch:** edit `/etc/pam.d/sudo`, `/etc/pam.d/system-local-login` or your display manager's file.

## Uninstall

Remove the `pam_facegate.so` lines from `/etc/pam.d/*` **first**, then:

```sh
sudo systemctl disable --now facegated
sudo rm /usr/bin/facegate /usr/bin/facegated /usr/lib/security/pam_facegate.so \
        /usr/lib/systemd/system/facegated.service
sudo rm -r /etc/facegate /var/lib/facegate     # deletes enrolled faces
```
