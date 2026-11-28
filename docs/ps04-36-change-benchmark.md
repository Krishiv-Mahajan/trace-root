# PS-04 36-Practice-Change Rules Consistency Benchmark

## 1. Benchmark Objective & Limitations
This benchmark evaluates **rules consistency** (R1–R6) across all **36 public practice changes** (`CH001`–`CH036`) in `data/PS04_Before_It_Breaks.xlsx` using the existing `ps04-export` binary.

> [!IMPORTANT]
> **Not an accuracy / F1 benchmark:** The official participant workbook contains no ground-truth impacted-component lists and no real-world outage labels. Accordingly, this report does **not** claim precision, recall, accuracy, F1, or outage probability; it verifies internal consistency with R1–R6, evidence provenance, and export completeness.

---

## 2. Dataset & Method
- **Dataset**: `data/PS04_Before_It_Breaks.xlsx` (`60` components, `107` dependencies, `600` telemetry rows, `36` practice changes, `6` rules).
- **Command**:
  ```bash
  cargo run -p wb-core-engine --features ps04-xlsx --bin ps04-export -- data/PS04_Before_It_Breaks.xlsx out/ps04_export_check
  ```
- **Schema evaluated**: Each `<change_id>.json` contains one object per exposed component (`component_id`, `risk`, `path`, `hops`, `reason`, `recommendation`, `confidence`), including the root (`hops = 0`) and all reachable dependents (`hops >= 1`).

---

## 3. Coverage Confirmation
All **36/36** practice changes (`CH001`–`CH036`) were exported and evaluated, yielding **115** total exposure rows (**36** root rows + **79** affected dependent rows).

---

## 4. Aggregate Metrics & Distributions

| Metric | Value | Notes |
|---|---:|---|
| Practice changes evaluated | 36 / 36 | `CH001`–`CH036` |
| Total affected dependents (`hops >= 1`) | 79 | Plus 36 root rows (`hops = 0`, `High`) |
| Dependent risk: **High** | 12 (15.2%) | `Hard` strength + `Confirmed` or `Observed` evidence |
| Dependent risk: **Degraded** | 38 (48.1%) | `Soft` strength + `Confirmed` or `Observed` evidence |
| Dependent risk: **Uncertain** | 29 (36.7%) | `Unknown` strength, `Inferred`, or missing evidence |
| Zero-dependent changes | 22 (61.1%) | `14` have no incoming consumers; `8` filtered by R2 contract mismatch |
| Direct-only changes (`max_hops = 1`) | 7 (19.4%) | `CH001`, `CH003`, `CH007`, `CH020`, `CH022`, `CH025`, `CH026` |
| Multi-hop changes (`max_hops >= 2`) | 7 (19.4%) | Depth range `2..=5` (`CH009` & `CH013` reach depth `5`) |
| Recommendation presence | 115 / 115 (100%) | Every root and dependent row includes a non-empty recommendation |
| `confidence` field | `null` on all 115 rows | Expected per [contract.md](./contract.md) (separate from R4–R5 risk) |

---

## 5. Change-by-Change Summary Table

*(Dependents = `hops >= 1`; `H/D/U` = High / Degraded / Uncertain counts among dependents; `Recs` = rows with non-empty recommendation / total rows in export.)*

| Change | Root | Change Type | Dependents | H / D / U | Max Hops | Recs | Classification Note |
|---|---|---|---:|---|---:|---:|---|
| CH001 | S036 | Unavailable | 1 | 0/1/0 | 1 | 2/2 | Direct only |
| CH002 | S033 | API incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH003 | S002 | Event incompatible | 1 | 1/0/0 | 1 | 2/2 | Direct only |
| CH004 | S023 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH005 | S057 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH006 | S009 | Event incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH007 | S002 | Schema incompatible | 1 | 0/1/0 | 1 | 2/2 | Direct only |
| CH008 | S001 | Event incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH009 | S006 | Event incompatible | 20 | 0/15/5 | 5 | 21/21 | Multi-hop |
| CH010 | S040 | Event incompatible | 5 | 1/0/4 | 2 | 6/6 | Multi-hop |
| CH011 | S026 | Event incompatible | 9 | 0/5/4 | 3 | 10/10 | Multi-hop |
| CH012 | S011 | API incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH013 | S006 | Unavailable | 22 | 1/15/6 | 5 | 23/23 | Multi-hop |
| CH014 | S056 | Event incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH015 | S029 | Unavailable | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH016 | S058 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH017 | S044 | Schema incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH018 | S011 | Unavailable | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH019 | S026 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH020 | S045 | Event incompatible | 1 | 1/0/0 | 1 | 2/2 | Direct only |
| CH021 | S040 | Schema incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH022 | S052 | API incompatible | 1 | 0/0/1 | 1 | 2/2 | Direct only |
| CH023 | S042 | API incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH024 | S046 | Schema incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH025 | S034 | Event incompatible | 1 | 1/0/0 | 1 | 2/2 | Direct only |
| CH026 | S060 | API incompatible | 1 | 1/0/0 | 1 | 2/2 | Direct only |
| CH027 | S060 | Auth incompatible | 4 | 0/0/4 | 2 | 5/5 | Multi-hop |
| CH028 | S059 | Schema incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH029 | S039 | API incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH030 | S058 | Unavailable | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH031 | S024 | Auth incompatible | 8 | 3/0/5 | 2 | 9/9 | Multi-hop |
| CH032 | S052 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH033 | S024 | API incompatible | 0 | 0/0/0 | 0 | 1/1 | R2 contract mismatch |
| CH034 | S001 | Event incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH035 | S011 | Auth incompatible | 0 | 0/0/0 | 0 | 1/1 | No incoming consumers |
| CH036 | S034 | Unavailable | 4 | 3/1/0 | 2 | 5/5 | Multi-hop |

---

## 6. Notable Anomalies & Investigations
1. **Zero-dependent changes (`22 / 36`)**:
   - `14` target components have zero incoming consumer edges in `Dependencies` (leaf consumers in the graph, e.g., `CH002`, `CH004`, `CH015`, `CH018`, `CH030`).
   - `8` target components (`CH014`, `CH017`, `CH019`, `CH021`, `CH023`, `CH024`, `CH032`, `CH033`) have incoming consumers, but none match the incompatible `ChangeType`'s required first-hop `ContractType` under R2.
2. **Large blast-radius pair (`CH009` vs `CH013` on `S006`)**:
   - `CH009` (`Event incompatible`) traverses `L008` (`Soft/Confirmed`, `Event`) and reaches `20` dependents (`15 Degraded`, `5 Uncertain`, depth `5`).
   - `CH013` (`Unavailable`) traverses `L008` plus `S006`'s `Data` edges (`L011` `Hard/Inferred` → `S008` `Uncertain`; `L013` `Hard/Confirmed` → `S009` `High`), yielding `22` dependents (`1 High`, `15 Degraded`, `6 Uncertain`, depth `5`).
3. **Same-root contrast (`CH026` vs `CH027` on `S060`; `CH003` vs `CH007` on `S002`)**:
   - `S060`: `API incompatible` (`CH026`) hits 1 `High` consumer (`L092`), whereas `Auth incompatible` (`CH027`) hits 4 `Uncertain` consumers (`L094` `Unknown/Inferred` + downstream).
   - `S002`: `Event incompatible` (`CH003`) hits `S003` (`High`), whereas `Schema incompatible` (`CH007`) hits `S001` (`Degraded`).

---

## 7. Rules-Consistency Findings
Automated checks across all `36` JSON exports (`115` rows):
- **Root invariants**: `0` violations (every root has `hops = 0`, `risk = "High"`, `path = []`).
- **Path / hop length**: `0` violations (`hops == path.len()` on all `115` rows).
- **High-risk evidence check**: `0` violations (no `High` dependent cites `Soft`/`Unknown` strength or `Inferred`/`missing` evidence).
- **Uncertain-risk check**: `0` violations (no `Uncertain` dependent cites `Hard/Soft` + `Confirmed/Observed` on its limiting edge).
- **Recommendation coverage**: `0` missing recommendations (`115/115` non-empty).

---

## 8. Confirmed Discrepancies
**None.** All `36` exported practice-change results conform to rules R1–R6 without code or rule modifications.

---

## 9. Limitations & Assumptions
- `ps04-export` outputs one selected path per exposed component (strongest risk, then fewest hops, then lexicographic `edge_id`); alternative weaker/longer paths are not listed in `<change_id>.json`.
- Workbook `Telemetry` rows (`600` observations) and `DataQualityWarning`s (`14` warnings) are not embedded in `ps04-export`'s per-change JSON schema (`confidence` remains `null`).
- No ground-truth labels exist in the workbook; R6 simulated exposure does not predict real-world outage probability.

---

## 10. Final Conclusion
Across all **36** public practice changes in `data/PS04_Before_It_Breaks.xlsx`, `ps04-export` produces **100% rules-consistent** (`R1`–`R6`), deterministic, and recommendation-complete JSON outputs (`0` structural, precedence, or evidence-tier discrepancies).
