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

# Download and verify the face models into ./models
models:
    ./packaging/models/fetch-models.sh models

# Build an Arch package with makepkg (from the current checkout) into packaging/arch
package:
    cd packaging/arch && FACEGATE_LOCAL={{justfile_directory()}} makepkg -f --cleanbuild

# Build release binaries (run as your user, before `sudo just install`)
build: models
    cargo build --release --locked

# Install to the system (needs root; run `just build` first). See docs/user/INSTALL.md.
install:
    install -Dm755 target/release/facegated /usr/bin/facegated
    install -Dm755 target/release/facegate /usr/bin/facegate
    install -Dm755 target/release/facegate-settings /usr/bin/facegate-settings
    install -Dm755 target/release/facegate-overlay /usr/bin/facegate-overlay
    install -Dm644 target/release/libpam_facegate.so /usr/lib/security/pam_facegate.so
    install -Dm644 packaging/systemd/facegated.service /usr/lib/systemd/system/facegated.service
    install -Dm644 packaging/systemd/facegate-overlay.service /usr/lib/systemd/user/facegate-overlay.service
    systemctl --global enable facegate-overlay.service
    install -Dm644 -t /usr/share/facegate/models models/face_detection_yunet_2023mar.onnx models/face_recognition_sface_2021dec.onnx
    test -e /etc/facegate/facegate.toml || install -Dm644 packaging/config/facegate.toml /etc/facegate/facegate.toml
    install -dm755 /etc/facegate/emitters
    install -Dm755 packaging/pam/facegate-pam.sh /usr/bin/facegate-pam
    install -Dm755 packaging/keys/facegate-keygen.sh /usr/bin/facegate-keygen
    install -Dm644 packaging/desktop/kcm_external_facegate.desktop /usr/share/plasma/systemsettings/externalmodules/kcm_external_facegate.desktop
    install -Dm644 packaging/polkit/io.github.blipblopblopblop.facegate.policy /usr/share/polkit-1/actions/io.github.blipblopblopblop.facegate.policy
    install -Dm644 packaging/desktop/io.github.blipblopblopblop.facegate.settings.desktop /usr/share/applications/io.github.blipblopblopblop.facegate.settings.desktop
    install -Dm644 packaging/desktop/io.github.blipblopblopblop.facegate.overlay.desktop /usr/share/applications/io.github.blipblopblopblop.facegate.overlay.desktop
    systemctl daemon-reload
    facegate-keygen
    systemctl restart facegated || true
