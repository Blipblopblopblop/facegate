# Privacy and Biometric Data

| Document ID | Revision | Status | Owner | Last updated |
|---|---|---|---|---|
| FG-PRV-001 | 1.0 | Approved | @Blipblopblopblop | 2026-12-08 |

## Principles

1. **Local only.** All processing happens on the device. Facegate has no
   network code, and the daemon runs with networking removed.
2. **Templates, not photos.** Enrolment stores numeric embeddings. Camera
   frames are held in memory only for the duration of an attempt.
3. **Off by default.** Failure snapshots are disabled unless an administrator
   enables `privacy.snapshot_failures`.
4. **User control.** `facegate remove` deletes a user's templates. Uninstalling
   the package removes `/var/lib/facegate` on purge.
5. **No telemetry.** Facegate never collects usage statistics.

## Data inventory

See [INVENTORY.md §4](INVENTORY.md#4-runtime-and-personal-data).

## Guidance for organisations

Face templates are biometric data. Many jurisdictions regulate them, including
the EU and UK GDPR (Article 9 special category) and Illinois BIPA. If you deploy
Facegate for employees:

* Get explicit, documented consent and always offer a non-biometric alternative.
  The password always works.
* Record the processing in your records of processing activities.
* Keep enrolment voluntary and self-service: users enrol themselves.
* Run a DPIA where required.
* Keep template encryption on (`facegate-keygen`, run by the installer) and use full-disk encryption.

This is not legal advice.
