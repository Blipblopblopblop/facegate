# Developer shortcuts. Install `just`: https://github.com/casey/just

default: check

# Everything CI runs
check: fmt-check clippy test deny

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

deny:
    cargo deny check

doc:
    cargo doc --workspace --no-deps

# Install to the system (needs root). See docs/user/INSTALL.md.
install: 
    cargo build --release
    install -Dm755 target/release/facegated /usr/bin/facegated
    install -Dm755 target/release/facegate /usr/bin/facegate
    install -Dm644 target/release/libpam_facegate.so /usr/lib/security/pam_facegate.so
    install -Dm644 packaging/systemd/facegated.service /usr/lib/systemd/system/facegated.service
    install -Dm644 -b packaging/config/facegate.toml /etc/facegate/facegate.toml
