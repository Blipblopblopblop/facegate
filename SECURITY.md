# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 0.1.x (developer preview) | ✅ latest release only |

From 1.0 on, the latest minor release and the previous one receive security fixes.

## Reporting a vulnerability

**Do not open a public issue.** Report privately through GitHub:
[**Report a vulnerability**](https://github.com/Blipblopblopblop/facegate/security/advisories/new).

Please include affected versions, hardware tier, reproduction steps and impact.
Spoofing reports (photos, screens, masks) are in scope. Include the camera model
and the `facegate doctor` output.

| Step | Target time |
|---|---|
| Acknowledgement | 3 business days |
| Initial assessment | 10 business days |
| Fix for critical/high issues | 30 days |
| Public advisory | When the fix is released, or after 90 days |

We credit reporters in the advisory unless they ask us not to.

## Scope

In scope: the PAM module, daemon, IPC, template storage, liveness, packaging
and default configuration. Out of scope: the inherent limits of face
authentication listed in [docs/THREAT_MODEL.md §4](docs/THREAT_MODEL.md#4-residual-risks-accepted),
and Tier C (RGB) spoofing with photos, which is documented behaviour.
