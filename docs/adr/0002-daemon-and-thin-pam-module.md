# ADR-0002: A system daemon owns the camera; the PAM module stays thin

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| FG-ADR-0002 | Accepted | 2026-12-08 | @Blipblopblopblop |

## Context
PAM modules run inside many different processes and privilege levels. Loading
a neural-network runtime and camera stack into each of them is slow and risky,
and it cannot be sandboxed.

## Decision
`facegated` runs as a sandboxed systemd service and does all camera, model and
template work. `pam_facegate.so` sends one JSON request over a Unix socket and
maps the answer to a PAM code. The daemon authorises callers with
`SO_PEERCRED`: root may ask about anyone, and other users only about themselves.

## Alternatives considered
* **Everything in the PAM module** (Howdy's approach): no daemon to manage, but slow cold start, no sandbox, and heavy dependencies loaded into privileged processes.
* **D-Bus** instead of a raw socket: richer tooling, but needs the D-Bus daemon at early login and a bigger client in the PAM module. We can revisit this for desktop integration (M3) without changing the PAM path.

## Consequences
* The service must be running. Socket activation is planned for M3.
* A sandboxed daemon makes it practical to keep models warm for fast unlocks.
* The protocol must be versioned (`PROTOCOL_VERSION`).
