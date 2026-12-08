# ADR-0004: Control IR emitters through UVC extension units

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| FG-ADR-0004 | Accepted | 2026-12-08 | @Blipblopblopblop |

## Context
On many laptops the IR flood emitter stays off under Linux because Windows
turns it on through a vendor-specific UVC Extension Unit (XU) control.
linux-enable-ir-emitter showed that sending the same control through the
`uvcvideo` driver's `UVCIOC_CTRL_QUERY` ioctl works on many devices.

## Decision
* `facegate-emitter` wraps `UVCIOC_CTRL_QUERY` directly with `libc::ioctl`. A unit test checks the ioctl number against the kernel value.
* Known-good configurations (`unit`, `selector`, `control` bytes) are stored per camera and applied by the daemon before each capture.
* Discovery (M1) enumerates XU units from the USB descriptors, saves the current value with `GET_CUR`, tries candidate values within the `GET_MIN`/`GET_MAX` range, detects success by comparing frame brightness, and always restores the original value on failure.
* Verified configurations are shared in `hardware/devices.toml`.

## Alternatives considered
* **Depend on linux-enable-ir-emitter**: an extra tool and service to install, and no integration with capture timing.
* **Kernel quirks upstream**: the best long-term fix per device, but slow. Facegate will document upstreaming as a goal.

## Consequences
* Writing XU controls can misconfigure a camera until power-cycle. Mitigated by restore-on-failure and user confirmation (risk R3 in the plan).
