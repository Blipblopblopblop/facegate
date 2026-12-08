# Governance

## Roles

| Role | Who | Rights and duties |
|---|---|---|
| **Lead maintainer** | @Blipblopblopblop | Roadmap, releases, final decisions, security response |
| **Maintainer** | listed in `.github/CODEOWNERS` | Review and merge, triage, releases in their area |
| **Contributor** | anyone | Issues, PRs, hardware reports, reviews |

## Decisions

* Everyday changes: lazy consensus through PR review by a code owner.
* Significant technical changes (architecture, security model, protocol, licences): an ADR in `docs/adr/`, open for comment at least 7 days, then accepted by the maintainers.
* Disagreements: discuss in the PR or issue. If unresolved, the lead maintainer decides and records the reasoning.

## Becoming a maintainer

After sustained, high-quality contributions and reviews (typically 3+ months),
an existing maintainer may nominate a contributor. They are added to CODEOWNERS
when no maintainer objects within 7 days. Inactive maintainers (12 months) move
to emeritus status.

## Repository rules

* `main` is protected. Changes arrive through PRs with green CI.
* Releases are tagged from `main` following [docs/dev/RELEASE_PROCESS.md](docs/dev/RELEASE_PROCESS.md).
* Controlled documents follow the register in [docs/INDEX.md](docs/INDEX.md).
