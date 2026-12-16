# ADR-0005: Run models with tract (pure Rust) instead of ONNX Runtime

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| FG-ADR-0005 | Accepted (supersedes the runtime choice in ADR-0003) | 2026-12-08 | @Blipblopblopblop |

## Context
ADR-0003 chose ONNX Runtime through the `ort` crate. In practice `ort` either
downloads a prebuilt C++ library at build time or links a system copy. Both
make packaging harder and put a large native library inside the sandboxed
daemon. The selected models (YuNet, about 0.2 MB, and SFace, about 37 MB) are small CNNs.

## Decision
Run inference with [`tract`](https://github.com/sonos/tract) (`tract-onnx`),
a pure-Rust ONNX runtime (MIT OR Apache-2.0). The model-licensing rules in
ADR-0003 still apply.

## Measurements (Dell Latitude 3440, i5-1335U class CPU, release build)
| Stage | Time |
|---|---|
| Load both models | 0.29 s (once, at daemon start) |
| YuNet detection, 640×640 input | ~155 ms |
| SFace embedding, 112×112 | ~75 ms |
| End-to-end unlock (camera open → 2 matching frames) | ~1.9–2.0 s |

YuNet 2023mar has its input fixed at 640×640 (smaller inputs fail shape
analysis), so the 640×360 IR frame is zero-padded.

## Alternatives considered
* **`ort`**: faster (SIMD-optimised kernels, optional OpenVINO), but adds a native dependency. Keep as an optional feature if latency targets are not met.
* **OpenCV DNN**: heavy C++ dependency. Rejected.

## Consequences
* No native ML libraries; the daemon is a single static-ish binary plus libc.
* Latency is about 0.5 s above the plan's 1.5 s p95 target. Follow-up: tracking-based detection skip, persistent camera warm-up, and an `ort` feature for comparison.
