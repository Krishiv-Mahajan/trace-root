# INNOVEDAM 2026 PS-04 checklist

Prototype scope: simulate technical component impact from the PS-04 workbook using a generic graph and one XLSX adapter. Run the demo locally against dataset inputs. Keep the workbook, private labels, and secrets out of public commits.

P1 owns the engine and adapter. P2 owns the output contract, risk rules, demo, evaluation, and submission docs. File paths below are proposed. A checked box means the feature has been completed and verified for PS-04. Existing upstream capabilities are marked as reuse candidates.

## Official workbook rules

- R1. Consumers rely on providers. Start at the changed provider and walk incoming edges to consumers.
- R2. `Unavailable` follows every first-hop contract. Incompatible changes follow only the matching first-hop contract (`API`, `Data`, `Event`, or `Auth`).
- R3. After the first hop, any contract type may be exposed.
- R4. `Hard` with `Confirmed` or `Observed` evidence gives `High`. `Soft` with either gives `Degraded`. Unknown strength or `Inferred` evidence gives `Uncertain`.
- R5. A path takes its weakest risk label, and the best eligible path wins for each component. The root is `High`. Cycles must terminate.
- R6. Results describe simulated exposure.

Our assumptions in the README specify `Schema incompatible → Data`, `High > Degraded > Uncertain`, the precedence of `Inferred` and unknown evidence, and one best path per affected component.

## Before implementation

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [x] Write the per-component contract `{component_id, risk, path, hops, reason, recommendation, confidence}`. Use workbook edge IDs in the path and cite official rule IDs in the reason. | P2 (P1 reviews) | `docs/contract.md` | Written |
| [x] Inspect all six sheets, confirm headers and change vocabulary, verify direction on L004, and keep the workbook in the ignored `data/` directory. | P1 | `.gitignore`, `data/PS04_Before_It_Breaks.xlsx` (local) | Verified, no reference-label sheet |

## Required, in build order

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Generic graph model with stable component IDs, domains, and directed adjacency. | P1 | `core-engine/src/lib.rs`, `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/model.rs`, `core-engine/src/graph.rs`, `core-engine/src/resource.rs` | Reuse candidate, pending |
| [x] XLSX adapter for components, dependencies, telemetry, practice changes, and official rule text. Validate headers, unique row IDs, and component references. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/xlsx.rs`, `core-engine/tests/ps04_xlsx.rs`, `core-engine/Cargo.toml`, `Cargo.lock` | Verified 60 components, 107 dependencies, 600 observations, 36 changes, and R1–R6 |
| [x] Preserve direction and hard, soft, and unknown dependency strength in the adapter. Keep strength distinct from contract type and evidence. Verify lookup from provider to consumer on L004. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/xlsx.rs`, `core-engine/tests/ps04_xlsx.rs` | Verified on the workbook |
| [ ] Traverse all reachable eligible dependencies for every supported change type. Remove the legacy one-hop cap from the PS-04 path. | P1 | `core-engine/src/ps04/impact.rs`, `core-engine/src/traversal.rs` | Reuse candidate, pending |
| [ ] Ensure cycles and self-loops terminate, with one result per affected ID. Reuse visited-state traversal and bound path work. | P1 | `core-engine/src/ps04/impact.rs`, `core-engine/src/traversal.rs` | Reuse candidate, pending |
| [ ] Apply `Unavailable`, `API incompatible`, `Auth incompatible`, `Event incompatible`, and `Schema incompatible` to traversal. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/impact.rs`, `core-engine/tests/ps04_xlsx.rs` | Types imported and `Schema incompatible → Data` tested, traversal pending |
| [ ] Classify `High`, `Degraded`, and `Uncertain` under R4–R5. Keep the weakest-link order and evidence precedence in one place. Keep confidence separate from risk. | P2 | `ps04-demo/src/risk.rs`, `README.md` | Pending |
| [ ] Return one best path per affected ID with workbook edge IDs and matching hops. Retain enough path evidence for P2 to justify a label when multiple routes disagree. | P1 | `core-engine/src/ps04/impact.rs` | Pending |
| [ ] Give a mitigation and a concrete pre-change test tied to the affected operation and path. | P2 | `ps04-demo/src/recommendation.rs` | Pending |
| [ ] Produce JSON and CSV from the same contracted result rows, with an explicit confidence value or unknown representation and consistent ordering. | P2 | `Cargo.toml`, `ps04-demo/Cargo.toml`, `ps04-demo/src/main.rs`, `ps04-demo/src/output.rs` | Pending |
| [ ] Run a reproducible benchmark over all 36 practice changes through the same analysis entry point as the demo. Report affected-ID F1 and exact component/risk pair precision, recall, and F1 when reference labels are available. Record label provenance, split or holdout, misses, and overpredictions. | P2 | `scripts/benchmark_ps04.py`, `docs/evaluation.md` | Waiting for reference-label check |
| [ ] Build a basic local UI for selecting or entering a change and seeing directed topology, direct and indirect impacts, paths, risk, evidence strength, and recommendations. | P2 | `web/src/ps04/`, `web/src/App.tsx`, `ps04-demo/src/main.rs` | Pending |
| [ ] Document setup, architecture, dataset boundaries, official rules, our assumptions, simulation scope, and evaluation evidence. Include a contribution table and distinguish WhatBreaks reuse from work done during the event. Preserve the MIT license and carry forward upstream and author credit. Confirm the source of the conflicting Rust manifest license fields before changing them. | P2 | `README.md`, `docs/architecture.md`, `docs/evaluation.md`, `REUSE_MANIFEST.md`, `UPSTREAM.md`, `AUTHORS`, `LICENSE` (preserve) | Assumptions written, remaining docs pending |
| [ ] Add and run dataset-only tests for cycles and self-loops, direction, unavailable service, incompatible contract, no dependents, missing data, and competing paths. Use small synthetic fixtures for committed tests. | P1 | `core-engine/tests/ps04_impact.rs`, `core-engine/tests/ps04_xlsx.rs` | Pending |
| [ ] Verify local setup from the documented instructions, capture demo and evaluation evidence, and check event-window commit history and staged files for accidental workbook or secret inclusion. | P2 | `README.md`, `docs/evaluation.md`, Git history | Pending |

## Impressive, after the required demo works and the baseline F1 is reviewed

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Attach telemetry evidence to edges. Reconcile the stated 600 illustrative observations and retain source references. | P1 | `core-engine/src/ps04/xlsx.rs`, `core-engine/src/ps04/telemetry.rs`, `core-engine/src/provenance.rs` | Deferred |
| [ ] Infer candidate links from telemetry, label them `inferred`, and preserve their evidence and uncertainty. | P1 | `core-engine/src/ps04/telemetry.rs`, `core-engine/src/ps04/model.rs` | Deferred |
| [ ] Add an evidence-based confidence score with a reason. Account for distance, underlying evidence, and inference. | P2 | `ps04-demo/src/risk.rs`, `ps04-demo/src/output.rs`, `docs/contract.md`, `README.md` | Deferred |
| [ ] Show which rule fired and the facts that triggered it. | P2 | `ps04-demo/src/risk.rs`, `ps04-demo/src/output.rs`, `web/src/ps04/`, `README.md` | Deferred |
| [ ] Make the topology interactive with selection and path highlighting. | P2 | `web/src/ps04/`, `web/src/components/DependencyGraph.tsx` (if reused) | Deferred |
| [ ] Show added, removed, and changed nodes and edges between workbook versions using stable IDs. | P1 | `core-engine/src/ps04/diff.rs`, `core-engine/src/ps04/model.rs` | Deferred |

## Extra if time

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Extra #1. Run a missing-edge stress test. Remove a fixed, recorded set of declared edges from an in-memory copy, rerun the same practice changes, and report changes in affected IDs, risk labels, and uncertainty. | P2 | `scripts/benchmark_ps04.py`, `docs/evaluation.md` | Deferred, approved |
| [ ] Summarize blast radius by risk and domain. | P2 | `ps04-demo/src/output.rs`, `web/src/ps04/` | Deferred |
| [ ] Rank mitigation options with an explicit rationale. | P2 | `ps04-demo/src/recommendation.rs`, `web/src/ps04/` | Deferred |
| [ ] Identify a critical impact path and explain its selection. | P1 | `core-engine/src/ps04/impact.rs` | Deferred |
| [ ] Surface data-quality warnings for missing, conflicting, or unresolved information. | P1 | `core-engine/src/ps04/xlsx.rs`, `core-engine/src/ps04/diagnostics.rs` | Deferred |
| [ ] Generate a one-page change impact report. | P2 | `ps04-demo/src/report.rs`, `web/src/ps04/` | Deferred |
| [ ] Compare two proposed changes side by side. | P2 | `web/src/ps04/` | Deferred |

## Later, README only

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Describe how future sources could plug in via adapters. | P2 | `README.md` | Deferred |
| [ ] Describe a future user-facing CLI. | P2 | `README.md` | Deferred |
