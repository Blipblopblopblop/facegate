# Documentation Index

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-IDX-001 | 1.3 | Approved | @Blipblopblopblop | 2026-12-16 |

The register of all controlled documents. Every document carries a header with
its ID, revision and status. Changes are recorded in
[REVISION_HISTORY.md](REVISION_HISTORY.md).

**ID scheme:** `FG-<TYPE>-<NNN>`. GOV = governance, PLN = planning,
ARC = architecture, INV = inventory, SEC = security, PRV = privacy,
HW = hardware, USR = user guide, DEV = developer guide, ADR = decision record,
REF = reference.

**Statuses:** Draft → In review → Approved → Superseded.

## Governance (repository root)

| ID | Document | Status |
|---|---|---|
| FG-GOV-001 | [README](../README.md) | Approved |
| FG-GOV-002 | [Contributing](../CONTRIBUTING.md) | Approved |
| FG-GOV-003 | [Code of Conduct](../CODE_OF_CONDUCT.md) | Approved |
| FG-GOV-004 | [Governance](../GOVERNANCE.md) | Approved |
| FG-GOV-005 | [Security policy](../SECURITY.md) | Approved |
| FG-GOV-006 | [Support](../SUPPORT.md) | Approved |
| FG-GOV-007 | [Changelog](../CHANGELOG.md) (software release history) | Living |
| FG-GOV-008 | Licences: [MIT](../LICENSE-MIT), [Apache-2.0](../LICENSE-APACHE) | Approved |

## Planning and architecture

| ID | Document | Status |
|---|---|---|
| FG-PLN-001 | [Project plan](PLAN.md) | Approved |
| FG-ARC-001 | [Architecture](ARCHITECTURE.md) | Approved |
| FG-INV-001 | [Inventory](INVENTORY.md) | Approved |
| FG-IDX-001 | Documentation index (this document) | Approved |
| FG-REF-001 | [Revision history](REVISION_HISTORY.md) | Living |
| FG-REF-002 | [Glossary](GLOSSARY.md) | Approved |

## Security and privacy

| ID | Document | Status |
|---|---|---|
| FG-SEC-001 | [Security model and hardware tiers](SECURITY_MODEL.md) | Approved |
| FG-SEC-002 | [Threat model](THREAT_MODEL.md) | Approved |
| FG-PRV-001 | [Privacy and biometric data](PRIVACY.md) | Approved |

## Hardware

| ID | Document | Status |
|---|---|---|
| FG-HW-001 | [Hardware support and database](HARDWARE.md) | Approved |

## User guides

| ID | Document | Status |
|---|---|---|
| FG-USR-001 | [Installation](user/INSTALL.md) | Approved |
| FG-USR-002 | [Configuration reference](user/CONFIGURATION.md) | Approved |
| FG-USR-003 | [Troubleshooting](user/TROUBLESHOOTING.md) | Draft |

## Developer guides

| ID | Document | Status |
|---|---|---|
| FG-DEV-001 | [Development setup](dev/DEVELOPMENT.md) | Approved |
| FG-DEV-002 | [Testing strategy](dev/TESTING.md) | Approved |
| FG-DEV-003 | [Release process](dev/RELEASE_PROCESS.md) | Approved |

## Architecture decision records

| ID | Decision | Status |
|---|---|---|
| FG-ADR-0000 | [ADR template](adr/0000-template.md) | n/a |
| FG-ADR-0001 | [Use Rust](adr/0001-use-rust.md) | Accepted |
| FG-ADR-0002 | [Daemon plus thin PAM module](adr/0002-daemon-and-thin-pam-module.md) | Accepted |
| FG-ADR-0003 | [ONNX Runtime and model licensing](adr/0003-onnx-runtime-and-models.md) | Accepted; runtime superseded by 0005 |
| FG-ADR-0004 | [IR emitter control via UVC extension units](adr/0004-ir-emitter-uvc-xu.md) | Accepted |
| FG-ADR-0005 | [tract (pure Rust) for inference](adr/0005-tract-inference.md) | Accepted |
| FG-ADR-0006 | [Native Qt/Kirigami settings app through cxx-qt](adr/0006-native-qt-kirigami-settings-app.md) | Accepted |
| FG-ADR-0007 | [On-screen scan overlay driven by daemon events](adr/0007-on-screen-overlay.md) | Accepted |
