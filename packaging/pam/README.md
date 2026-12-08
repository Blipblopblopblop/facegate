# PAM integration examples

Add **one** line above the password module of the service you want, e.g.
`/etc/pam.d/sudo`:

```text
auth  sufficient  pam_facegate.so
```

`sufficient` means a face match logs you in, and any other outcome (no face,
no camera, daemon down, timeout) falls through to your password. Never use
`required` or `requisite`: that would lock you out when the camera fails.

Distribution notes (Debian `pam-auth-update`, Fedora `authselect`, Arch) are in
[`docs/user/INSTALL.md`](../../docs/user/INSTALL.md).
