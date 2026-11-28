# INNOVEDAM 2026 PS-04 checklist

Prototype scope: simulate technical component impact from the PS-04 workbook using a generic graph and one XLSX adapter. Run the demo locally against dataset inputs. Keep the workbook, private labels, and secrets out of public commits.

**Session scope (P1):** Engine, adapter, telemetry, inferred links, dataset diff, critical path, and data-quality warnings. Start only the P1 item selected for this session.

**P2 (teammate):** The teammate owns every row with this label, including the UI, benchmark, recommendations, confidence scoring, rule explanations, documentation, and report exports. If a P1 item requires a change to a P2 file, stop and report the dependency before editing it.

File paths below are proposed. A checked box means the feature has been completed and verified for PS-04. Existing upstream capabilities are marked as reuse candidates.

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
| [x] Write the per-component contract `{component_id, risk, path, hops, reason, recommendation, confidence}`. Use workbook edge IDs in the path and cite official rule IDs in the reason. | P2 (teammate) | `docs/contract.md` | Written |
| [x] Inspect all six sheets, confirm headers and change vocabulary, verify direction on L004, and keep the workbook in the ignored `data/` directory. | P1 | `.gitignore`, `data/PS04_Before_It_Breaks.xlsx` (local) | Verified, no reference-label sheet |

## Required, in build order

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [x] Generic impact graph with stable component IDs and directed adjacency. The XLSX adapter retains domain metadata. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/impact.rs` | Verified |
| [x] XLSX adapter for components, dependencies, telemetry, practice changes, and official rule text. Validate headers, unique row IDs, and component references. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/xlsx.rs`, `core-engine/tests/ps04_xlsx.rs`, `core-engine/Cargo.toml`, `Cargo.lock` | Verified 60 components, 107 dependencies, 600 observations, 36 changes, and R1–R6 |
| [x] Preserve direction and hard, soft, and unknown dependency strength in the adapter. Keep strength distinct from contract type and evidence. Verify lookup from provider to consumer on L004. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/xlsx.rs`, `core-engine/tests/ps04_xlsx.rs` | Verified on the workbook |
| [x] Traverse all reachable eligible dependencies for every supported change type. | P1 | `core-engine/src/ps04/impact.rs` | Verified without a hop cap |
| [x] Ensure cycles and self-loops terminate, with one result per affected ID. Bound graph search to one pass per risk level. | P1 | `core-engine/src/ps04/impact.rs` | Verified with a cycle and a self-loop |
| [x] Apply `Unavailable`, `API incompatible`, `Auth incompatible`, `Event incompatible`, and `Schema incompatible` to traversal. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/impact.rs`, `core-engine/tests/ps04_xlsx.rs` | Verified first-hop filtering and `Schema incompatible → Data` |
| [x] Classify `High`, `Degraded`, and `Uncertain` under R4–R5. Keep the weakest-link order and evidence precedence in one place. Keep confidence separate from risk. | P2 (teammate) | `core-engine/src/ps04/impact.rs`, `README.md` | Verified |
| [x] Return one best path per affected ID with workbook edge IDs and matching hops. | P1 | `core-engine/src/ps04/impact.rs` | Verified on competing paths |
| [x] Give a concrete pre-change test tied to the affected operation and path. | P2 (teammate) | `core-engine/src/ps04/impact.rs` | Contract-specific test recommendations in exports |
| [x] Produce JSON and CSV from the same contracted result rows, with an explicit confidence value or unknown representation and consistent ordering. | P2 (teammate) | `core-engine/Cargo.toml`, `core-engine/src/ps04/export.rs`, `.gitignore` | Exported all 36 changes locally |
| [ ] Run a reproducible benchmark over all 36 practice changes through the same analysis entry point as the demo. Report affected-ID F1 and exact component/risk pair precision, recall, and F1 when reference labels are available. Record label provenance, split or holdout, misses, and overpredictions. | P2 (teammate) | `scripts/benchmark_ps04.py`, `docs/evaluation.md` | Waiting for reference-label check |
| [ ] Build a basic local UI for selecting or entering a change and seeing directed topology, direct and indirect impacts, paths, risk, evidence strength, and recommendations. | P2 (teammate) | `web/src/ps04/`, `web/src/App.tsx`, `ps04-demo/src/main.rs` | Pending |
| [ ] Document setup, architecture, dataset boundaries, official rules, our assumptions, simulation scope, and evaluation evidence. Include a contribution table and distinguish WhatBreaks reuse from work done during the event. Preserve the MIT license and carry forward upstream and author credit. Confirm the source of the conflicting Rust manifest license fields before changing them. | P2 (teammate) | `README.md`, `docs/architecture.md`, `docs/evaluation.md`, `REUSE_MANIFEST.md`, `UPSTREAM.md`, `AUTHORS`, `LICENSE` (preserve) | Assumptions written, remaining docs pending |
| [x] Add and run dataset-only tests for cycles and self-loops, direction, unavailable service, incompatible contract, no dependents, missing data, and competing paths. | P1 | `core-engine/tests/ps04_impact.rs`, `core-engine/tests/ps04_xlsx.rs` | Synthetic tests and opt-in local workbook tests passed |
| [ ] Verify local setup from the documented instructions, capture demo and evaluation evidence, and check event-window commit history and staged files for accidental workbook or secret inclusion. | P2 (teammate) | `README.md`, `docs/evaluation.md`, Git history | Pending |

## Impressive, after the required demo works and the baseline F1 is reviewed

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Attach telemetry evidence to edges. Reconcile the stated 600 illustrative observations and retain source references. | P1 | `core-engine/src/ps04/mod.rs`, `core-engine/src/ps04/xlsx.rs`, `core-engine/src/ps04/telemetry.rs`, `core-engine/tests/ps04_telemetry.rs` | Engine verified on all 600 rows. Optional result view tested. Standard exporter integration requires P2 (teammate). |
| [x] Infer candidate links from telemetry, label them `inferred`, and preserve their evidence and uncertainty. | P1 | `core-engine/src/ps04/inference.rs`, `core-engine/tests/ps04_inference.rs` | Engine candidates with source rows and unknown strength and contract. Declared graph unchanged. |
| [ ] Add an evidence-based confidence score with a reason. Account for distance, underlying evidence, and inference. | P2 (teammate) | `ps04-demo/src/risk.rs`, `ps04-demo/src/output.rs`, `docs/contract.md`, `README.md` | Deferred |
| [ ] Show which rule fired and the facts that triggered it. | P2 (teammate) | `ps04-demo/src/risk.rs`, `ps04-demo/src/output.rs`, `web/src/ps04/`, `README.md` | Deferred |
| [ ] Make the topology interactive with selection and path highlighting. | P2 (teammate) | `web/src/ps04/`, `web/src/components/DependencyGraph.tsx` (if reused) | Deferred |
| [ ] Show added, removed, and changed nodes and edges between workbook versions using stable IDs. | P1 | `core-engine/src/ps04/diff.rs`, `core-engine/src/ps04/model.rs` | Deferred |

## Extra if time

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Extra #1. Run a missing-edge stress test. Remove a fixed, recorded set of declared edges from an in-memory copy, rerun the same practice changes, and report changes in affected IDs, risk labels, and uncertainty. | P2 (teammate) | `scripts/benchmark_ps04.py`, `docs/evaluation.md` | Deferred, approved |
| [ ] Summarize blast radius by risk and domain. | P2 (teammate) | `ps04-demo/src/output.rs`, `web/src/ps04/` | Deferred |
| [ ] Rank mitigation options with an explicit rationale. | P2 (teammate) | `ps04-demo/src/recommendation.rs`, `web/src/ps04/` | Deferred |
| [ ] Identify a critical impact path and explain its selection. | P1 | `core-engine/src/ps04/impact.rs` | Deferred |
| [x] Surface data-quality warnings for missing, conflicting, or unresolved information. | P1 | `core-engine/src/ps04/diagnostics.rs`, `core-engine/src/ps04/telemetry.rs`, `core-engine/tests/ps04_diagnostics.rs` | Engine warnings with workbook record IDs and telemetry row references |
| [ ] Generate a one-page change impact report. | P2 (teammate) | `ps04-demo/src/report.rs`, `web/src/ps04/` | Deferred |
| [ ] Compare two proposed changes side by side. | P2 (teammate) | `web/src/ps04/` | Deferred |

## Later, README only

| Checklist | Owner | Files | Status |
| --- | --- | --- | --- |
| [ ] Describe how future sources could plug in via adapters. | P2 (teammate) | `README.md` | Deferred |
| [ ] Describe a future user-facing CLI. | P2 (teammate) | `README.md` | Deferred |
