# Release Process

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-DEV-003 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

Versioning follows [SemVer](https://semver.org/). Before 1.0, minor versions
may break the configuration or IPC protocol. Such changes are listed under
**Breaking** in the changelog.

1. Make sure all milestone issues are closed or moved.
2. Create a branch `release/vX.Y.Z`.
3. Bump `workspace.package.version` in `Cargo.toml`.
4. Move **Unreleased** entries in `CHANGELOG.md` into a new version section dated today.
5. Update `docs/INVENTORY.md` versions and any document revisions; log them in `docs/REVISION_HISTORY.md`.
6. Open a PR. CI must be green and CODEOWNERS must approve.
7. After merge: `git tag -s vX.Y.Z -m "Facegate vX.Y.Z"` and `git push origin vX.Y.Z`.
8. The release workflow (M5) builds packages, an SBOM and provenance, signs with cosign and drafts the GitHub release.
9. Publish the release notes and announce in Discussions.

**Security releases** follow [SECURITY.md](../../SECURITY.md): fix on a private
fork from a GitHub Security Advisory, then release and publish the advisory
together.
