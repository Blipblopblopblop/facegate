# ADR-0003: ONNX Runtime for inference; only permissively licensed model weights

| Document ID | Status | Date | Deciders |
|---|---|---|---|
| FG-ADR-0003 | Accepted; runtime choice superseded by ADR-0005 | 2026-12-08 | @Blipblopblopblop |

## Context
We need face detection with landmarks, a face embedding model and, later,
liveness models. Many popular pretrained face models, including several
InsightFace/ArcFace releases and the dlib 68-point landmark model, have
**non-commercial** licences that are incompatible with an MIT/Apache project
used by enterprises.

## Decision
* Run models with ONNX Runtime through the `ort` crate, using the CPU execution provider by default and OpenVINO or other providers as optional features.
* Accept only model weights whose licence allows commercial use and redistribution, such as MIT, Apache-2.0 or BSD. Selected: OpenCV Zoo **YuNet 2023mar** (MIT) and **SFace 2021dec** (Apache-2.0). Licences were confirmed from the upstream `LICENSE` files on 2026-12-08 and are recorded with SHA-256 hashes in [INVENTORY.md §6](../INVENTORY.md#6-model-weights).
* Models ship in a separate package and are never committed to this repository.

## Alternatives considered
* **dlib**: proven (Howdy uses it), but a C++ build dependency, and the 68-point landmark model is non-commercial.
* **tract** (pure Rust ONNX): no C++ runtime. Kept as a fallback if `ort` packaging becomes a problem.
* **Training our own models**: maximum licence control, but out of scope before 1.0.

## Consequences
* A licence review is part of the definition of done for M2.4.
* Accuracy targets in [PLAN.md](../PLAN.md) must be met with permissive models.
