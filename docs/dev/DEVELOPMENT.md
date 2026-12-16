# Development Setup

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-DEV-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

## Toolchain

```sh
# Arch / CachyOS
sudo pacman -S rustup just cargo-deny pam
rustup default stable && rustup component add rustfmt clippy
```

`rust-toolchain.toml` pins the stable channel with rustfmt and clippy. The
MSRV is **1.88** (edition 2024) and is tested in CI.

## Everyday commands

| Command | Does |
|---|---|
| `just` / `just check` | fmt check, clippy `-D warnings`, tests, cargo-deny: the same as CI |
| `just fmt` | Format |
| `just test` | Tests |
| `just doc` | API docs to `target/doc` |
| `cargo run -p facegate-cli -- devices` | List cameras |
| `cargo run -p facegated -- --socket /tmp/fg.sock --state-dir /tmp/fg` | Run the daemon unprivileged for development |

## Repository layout

```text
crates/            Rust workspace (see docs/ARCHITECTURE.md)
docs/              Controlled documentation (see docs/INDEX.md)
hardware/          Hardware compatibility database
packaging/         systemd unit, PAM examples, default config
.github/           CI, templates, CODEOWNERS, Dependabot
```

## Code rules

* `unsafe` only for FFI. Each block needs a `// SAFETY:` comment (clippy `undocumented_unsafe_blocks`).
* No `unwrap()`/`expect()` in the PAM module or the daemon's request path.
* Never log embeddings or images.
* Commits follow [Conventional Commits](https://www.conventionalcommits.org/) (`feat:`, `fix:`, `docs:` …).

## Testing PAM safely

Use a dedicated service file instead of `sudo`:

```sh
sudo tee /etc/pam.d/facegate-test <<'PAM'
auth  sufficient  pam_facegate.so
auth  required    pam_deny.so
PAM
# then test with pamtester (AUR/apt):  pamtester facegate-test "$USER" authenticate
```
