# Contributing to Facegate

Thank you for helping! By participating you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

## Ways to help

1. **Hardware reports.** Run `facegate devices` and open a *Hardware report* issue.
2. **Bug reports.** Use the bug template with `facegate doctor` output.
3. **Code and docs.** Pick an issue labelled `good first issue` or `help wanted`, or ask in Discussions first for larger changes.

## Workflow

1. Fork the repository and branch from `main` (`feat/…`, `fix/…`, `docs/…`).
2. Set up the toolchain: [docs/dev/DEVELOPMENT.md](docs/dev/DEVELOPMENT.md).
3. Make your change with tests. Run `just check`.
4. Update the docs:
   * user-facing behaviour → `docs/user/`
   * new files, paths or dependencies → `docs/INVENTORY.md`
   * any controlled document → its header revision plus a row in `docs/REVISION_HISTORY.md`
   * significant design decisions → a new ADR in `docs/adr/`
   * `CHANGELOG.md` under **Unreleased**
5. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages.
6. Open a pull request using the template. CI must pass and a code owner must approve.

## Security-sensitive changes

Changes to `crates/pam-facegate`, `crates/facegated`, the IPC protocol,
template storage or liveness need a review of
[docs/THREAT_MODEL.md](docs/THREAT_MODEL.md) in the PR description.

## Never commit

Face images, embeddings, model weights, or datasets. `.gitignore` blocks
`*.onnx` and `/models/`.

## Licensing

Contributions are dual licensed under MIT OR Apache-2.0, as described in the
README, with no extra terms. Sign off your commits (`git commit -s`) to certify
the [Developer Certificate of Origin](https://developercertificate.org/).
