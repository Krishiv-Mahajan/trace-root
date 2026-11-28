#!/usr/bin/env python3
"""
Full Integrated PS-04 Benchmark Harness (All 36 Public Practice Changes).

Evaluates the integrated Go + Rust gRPC PS-04 API:
  - GET  /api/v1/ps04/dataset
  - POST /api/v1/ps04/analyze

Uses an independent Python simple-path DFS oracle implementing PS-04 rules R1-R5
over the raw components and dependencies from the dataset, plus structural and
consistency invariant checks. Does NOT fabricate ground truth or claim Category D
(actual outage prediction).
"""

from __future__ import annotations

import argparse
import csv
import http.cookiejar
import json
import sys
import time
import urllib.error
import urllib.request
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


RISK_ORDER = {"Uncertain": 0, "Degraded": 1, "High": 2}


def risk_min(a: str, b: str) -> str:
    return a if RISK_ORDER[a] <= RISK_ORDER[b] else b


def risk_max(a: str, b: str) -> str:
    return a if RISK_ORDER[a] >= RISK_ORDER[b] else b


def oracle_edge_risk(dep: dict[str, Any]) -> str:
    """R4: Hard+Confirmed/Observed=High; Soft+Confirmed/Observed=Degraded; else Uncertain."""
    strength = (dep.get("strength") or "").strip()
    evidence = (dep.get("evidence") or "").strip()
    if strength == "Hard" and evidence in ("Confirmed", "Observed"):
        return "High"
    if strength == "Soft" and evidence in ("Confirmed", "Observed"):
        return "Degraded"
    return "Uncertain"


def oracle_first_hop_eligible(change_type: str, contract_type: str) -> bool:
    """R2: Unavailable matches all; *Incompatible matches its corresponding contract type."""
    ch = (change_type or "").strip().lower()
    ct = (contract_type or "").strip().lower()
    if ch == "unavailable":
        return True
    mapping = {
        "apiincompatible": "api",
        "api incompatible": "api",
        "authincompatible": "auth",
        "auth incompatible": "auth",
        "eventincompatible": "event",
        "event incompatible": "event",
        "schemaincompatible": "data",
        "schema incompatible": "data",
    }
    return ct == mapping.get(ch)


@dataclass
class OracleExposure:
    component_id: str
    risk: str
    min_hops: int
    strongest_min_hops: int


def independent_oracle(
    component_ids: set[str],
    dependencies: list[dict[str, Any]],
    target: str,
    change_type: str,
) -> dict[str, OracleExposure]:
    """Independent simple-path DFS evaluator implementing PS-04 rules R1-R5."""
    if target not in component_ids:
        raise ValueError(f"Target {target!r} not in component_ids")

    # R1: provider -> consumer
    adj: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for dep in dependencies:
        adj[dep["provider_id"]].append(dep)

    best: dict[str, OracleExposure] = {
        target: OracleExposure(
            component_id=target,
            risk="High",
            min_hops=0,
            strongest_min_hops=0,
        )
    }
    visited_on_path: set[str] = {target}

    def dfs(current: str, hops: int, path_risk: str | None) -> None:
        for edge in adj.get(current, []):
            if hops == 0 and not oracle_first_hop_eligible(
                change_type, edge.get("contract_type", "")
            ):
                continue
            nxt = edge["consumer_id"]
            if nxt in visited_on_path:
                continue

            visited_on_path.add(nxt)
            erisk = oracle_edge_risk(edge)
            next_risk = erisk if path_risk is None else risk_min(path_risk, erisk)
            next_hops = hops + 1

            if nxt not in best:
                best[nxt] = OracleExposure(
                    component_id=nxt,
                    risk=next_risk,
                    min_hops=next_hops,
                    strongest_min_hops=next_hops,
                )
            else:
                existing = best[nxt]
                existing.min_hops = min(existing.min_hops, next_hops)
                if RISK_ORDER[next_risk] > RISK_ORDER[existing.risk]:
                    existing.risk = next_risk
                    existing.strongest_min_hops = next_hops
                elif next_risk == existing.risk:
                    existing.strongest_min_hops = min(
                        existing.strongest_min_hops, next_hops
                    )

            dfs(nxt, next_hops, next_risk)
            visited_on_path.remove(nxt)

    dfs(target, 0, None)
    return best


@dataclass
class Counts:
    tp: int = 0
    fp: int = 0
    fn: int = 0

    def precision(self) -> float:
        denom = self.tp + self.fp
        return 1.0 if denom == 0 else self.tp / denom

    def recall(self) -> float:
        denom = self.tp + self.fn
        return 1.0 if denom == 0 else self.tp / denom

    def f1(self) -> float:
        p = self.precision()
        r = self.recall()
        return 0.0 if (p + r) == 0 else (2.0 * p * r) / (p + r)

    def to_dict(self) -> dict[str, Any]:
        return {
            "tp": self.tp,
            "fp": self.fp,
            "fn": self.fn,
            "precision": round(self.precision(), 6),
            "recall": round(self.recall(), 6),
            "f1": round(self.f1(), 6),
        }


def http_json(
    opener: urllib.request.OpenerDirector,
    method: str,
    url: str,
    payload: dict[str, Any] | None = None,
    extra_headers: dict[str, str] | None = None,
    timeout: float = 15.0,
) -> tuple[int | None, Any, str | None, float]:
    """Perform HTTP request and return (status_code, parsed_json, error_msg, latency_ms)."""
    data = None
    headers = {"Accept": "application/json"}
    if extra_headers:
        headers.update(extra_headers)
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    t0 = time.perf_counter()
    try:
        with opener.open(req, timeout=timeout) as resp:
            raw_bytes = resp.read()
            latency_ms = (time.perf_counter() - t0) * 1000.0
            status = resp.getcode()
            try:
                parsed = json.loads(raw_bytes.decode("utf-8"))
                return status, parsed, None, latency_ms
            except json.JSONDecodeError as exc:
                return status, None, f"Malformed JSON response: {exc}", latency_ms
    except urllib.error.HTTPError as exc:
        latency_ms = (time.perf_counter() - t0) * 1000.0
        body = exc.read().decode("utf-8", errors="replace")
        return exc.code, None, f"HTTP {exc.code}: {body}", latency_ms
    except urllib.error.URLError as exc:
        latency_ms = (time.perf_counter() - t0) * 1000.0
        return None, None, f"Connection error: {exc.reason}", latency_ms
    except Exception as exc:  # noqa: BLE001
        latency_ms = (time.perf_counter() - t0) * 1000.0
        return None, None, f"Unexpected request error: {exc}", latency_ms


def validate_analyze_response(
    target: str,
    change_type: str,
    resp: Any,
    dep_by_id: dict[str, dict[str, Any]],
) -> tuple[list[str], dict[str, Any]]:
    """
    Validate required response fields and Category C consistency invariants.
    Returns (invariant_errors, extracted_metrics).
    """
    errors: list[str] = []
    if not isinstance(resp, dict):
        return ["Response body is not a JSON object"], {}

    required_top = ["change", "root_component", "summary", "exposures", "rules", "limitations"]
    missing_top = [k for k in required_top if k not in resp or resp[k] is None]
    if missing_top:
        errors.append(f"Missing required top-level fields: {missing_top}")
        return errors, {}

    summary = resp["summary"]
    required_summary = [
        "total_exposed",
        "direct_count",
        "indirect_count",
        "max_hops",
        "high_risk_count",
        "degraded_risk_count",
        "uncertain_risk_count",
    ]
    missing_sum = [k for k in required_summary if k not in summary or summary[k] is None]
    if missing_sum:
        errors.append(f"Missing summary fields: {missing_sum}")
        return errors, {}

    exposures = resp["exposures"]
    if not isinstance(exposures, list):
        errors.append("exposures is not a list")
        return errors, {}

    # Check root exposure
    roots = [e for e in exposures if e.get("component_id") == target]
    if len(roots) != 1:
        errors.append(f"Expected exactly 1 root exposure for {target}, got {len(roots)}")
    else:
        root_exp = roots[0]
        if root_exp.get("hops") != 0 or root_exp.get("risk") != "High" or root_exp.get("path") != []:
            errors.append(f"Invalid root exposure invariants: {root_exp}")

    dependents = [e for e in exposures if e.get("component_id") != target]

    # Summary arithmetic checks
    total_exposed = summary["total_exposed"]
    direct_count = summary["direct_count"]
    indirect_count = summary["indirect_count"]
    max_hops = summary["max_hops"]
    high_cnt = summary["high_risk_count"]
    deg_cnt = summary["degraded_risk_count"]
    unc_cnt = summary["uncertain_risk_count"]

    if total_exposed != len(dependents):
        errors.append(
            f"summary.total_exposed ({total_exposed}) != non-root exposures ({len(dependents)})"
        )
    if total_exposed != direct_count + indirect_count:
        errors.append(
            f"summary.total_exposed ({total_exposed}) != direct ({direct_count}) + indirect ({indirect_count})"
        )
    if total_exposed != high_cnt + deg_cnt + unc_cnt:
        errors.append(
            f"summary.total_exposed ({total_exposed}) != sum(risk counts) ({high_cnt + deg_cnt + unc_cnt})"
        )

    actual_direct_list = [e for e in dependents if e.get("hops") == 1]
    actual_indirect_list = [e for e in dependents if (e.get("hops") or 0) >= 2]
    actual_max_hops = max((e.get("hops", 0) for e in dependents), default=0)

    if direct_count != len(actual_direct_list):
        errors.append(f"summary.direct_count ({direct_count}) != hops==1 count ({len(actual_direct_list)})")
    if indirect_count != len(actual_indirect_list):
        errors.append(f"summary.indirect_count ({indirect_count}) != hops>=2 count ({len(actual_indirect_list)})")
    if max_hops != actual_max_hops:
        errors.append(f"summary.max_hops ({max_hops}) != max(hops) ({actual_max_hops})")

    # Path continuity, R2, R4/R5 weakest-link, acyclicity, path_edges consistency
    uncertain_edge_ids: set[str] = set()
    for exp in dependents:
        cid = exp.get("component_id")
        hops = exp.get("hops")
        path = exp.get("path") or []
        path_edges = exp.get("path_edges") or []
        if not isinstance(hops, int) or hops <= 0 or hops != len(path):
            errors.append(f"{cid}: invalid hops={hops} vs len(path)={len(path)}")
            continue
        if len(path_edges) != len(path):
            errors.append(f"{cid}: len(path_edges)={len(path_edges)} != len(path)={len(path)}")

        curr = target
        seen_nodes = {curr}
        weakest = "High"
        for idx, edge_id in enumerate(path):
            dep = dep_by_id.get(edge_id)
            if dep is None:
                errors.append(f"{cid}: unknown edge_id {edge_id!r} in path")
                break
            if dep["provider_id"] != curr:
                errors.append(
                    f"{cid}: broken continuity on {edge_id}: expected provider {curr}, got {dep['provider_id']}"
                )
                break
            if idx == 0 and not oracle_first_hop_eligible(change_type, dep.get("contract_type", "")):
                errors.append(
                    f"{cid}: R2 violation on first-hop {edge_id} contract {dep.get('contract_type')} for {change_type}"
                )
            nxt = dep["consumer_id"]
            if nxt in seen_nodes:
                errors.append(f"{cid}: R5 cycle in path {path} at {nxt}")
                break
            seen_nodes.add(nxt)
            erisk = oracle_edge_risk(dep)
            if erisk == "Uncertain":
                uncertain_edge_ids.add(edge_id)
            weakest = risk_min(weakest, erisk)
            curr = nxt
        else:
            if curr != cid:
                errors.append(f"{cid}: path ends at {curr}")
            if exp.get("risk") != weakest:
                errors.append(f"{cid}: weakest-link risk mismatch: got {exp.get('risk')}, expected {weakest}")

    # Critical path invariant
    cp = resp.get("critical_path")
    if total_exposed == 0:
        if cp is not None:
            errors.append(f"Expected critical_path=None for zero-impact scenario, got {cp}")
    else:
        if cp is None:
            errors.append("Expected non-null critical_path when total_exposed > 0")
        else:
            highest_non_root_risk = max((e["risk"] for e in dependents), key=lambda r: RISK_ORDER[r])
            if cp.get("risk") != highest_non_root_risk:
                errors.append(
                    f"critical_path.risk ({cp.get('risk')}) != highest dependent risk ({highest_non_root_risk})"
                )
            cp_path = cp.get("path") or []
            if not cp_path:
                errors.append("critical_path.path is empty")
            expected_affected = sorted(
                e["component_id"]
                for e in dependents
                if e["risk"] == highest_non_root_risk
                and (e.get("path") or [])[: len(cp_path)] == cp_path
            )
            if sorted(cp.get("affected_components") or []) != expected_affected:
                errors.append(
                    f"critical_path.affected_components mismatch: got {cp.get('affected_components')}, expected {expected_affected}"
                )

    # Limitations check
    limitations = resp["limitations"]
    if not any("R6:" in msg for msg in limitations):
        errors.append("Missing R6 limitation notice in limitations")
    if unc_cnt > 0 and not any("Uncertain" in msg for msg in limitations):
        errors.append("uncertain_risk_count > 0 but no Uncertain limitation reported")

    extracted = {
        "total_exposed": total_exposed,
        "direct_count": direct_count,
        "indirect_count": indirect_count,
        "max_hops": max_hops,
        "risk_distribution": {
            "High": high_cnt,
            "Degraded": deg_cnt,
            "Uncertain": unc_cnt,
        },
        "exposed_ids": sorted(e["component_id"] for e in dependents),
        "exposures_by_id": {e["component_id"]: e for e in dependents},
        "critical_path": cp,
        "uncertain_edges_in_paths": sorted(uncertain_edge_ids),
        "limitations": limitations,
    }
    return errors, extracted


def normalize_for_determinism(resp: dict[str, Any]) -> dict[str, Any]:
    """Normalize API response for determinism comparison across repeated runs."""
    return resp


def main() -> int:
    parser = argparse.ArgumentParser(description="PS-04 Full 36-Scenario Integrated Benchmark")
    parser.add_argument("--base-url", default="http://localhost:8080", help="API base URL")
    parser.add_argument("--out-dir", default="out/ps04_benchmark", help="Output directory")
    parser.add_argument("--determinism-runs", type=int, default=3, help="Runs per determinism scenario")
    parser.add_argument(
        "--determinism-scenarios",
        default="CH001,CH002,CH009,CH013",
        help="Comma-separated change IDs for determinism checks",
    )
    parser.add_argument("--timeout", type=float, default=15.0, help="HTTP timeout seconds")
    args = parser.parse_args()

    base_url = args.base_url.rstrip("/")
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    cookie_jar = http.cookiejar.CookieJar()
    opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(cookie_jar))

    # 0. Obtain CSRF token + cookie for POST requests
    csrf_status, csrf_json, csrf_err, _ = http_json(
        opener, "GET", f"{base_url}/api/csrf-token", timeout=args.timeout
    )
    if csrf_err or csrf_status != 200 or not isinstance(csrf_json, dict) or not csrf_json.get("csrfToken"):
        print(f"FATAL: Failed to obtain CSRF token from {base_url}/api/csrf-token: {csrf_err or csrf_json}", file=sys.stderr)
        return 1
    post_headers = {"X-CSRF-Token": csrf_json["csrfToken"]}

    # 1. Load dataset from API
    ds_status, ds_json, ds_err, ds_ms = http_json(
        opener, "GET", f"{base_url}/api/v1/ps04/dataset", timeout=args.timeout
    )
    if ds_err or ds_status != 200 or not isinstance(ds_json, dict):
        print(f"FATAL: Failed to load dataset from {base_url}/api/v1/ps04/dataset: {ds_err}", file=sys.stderr)
        return 1

    components = ds_json.get("components") or []
    dependencies = ds_json.get("dependencies") or []
    changes = sorted(ds_json.get("changes") or [], key=lambda c: c["change_id"])
    warnings = ds_json.get("warnings") or []
    ds_summary = ds_json.get("summary") or {}

    comp_ids = {c["component_id"] for c in components}
    dep_by_id = {d["edge_id"]: d for d in dependencies}

    print(
        f"Loaded dataset: {len(components)} components, {len(dependencies)} dependencies, "
        f"{len(changes)} changes, {len(warnings)} warnings ({ds_ms:.1f} ms)"
    )

    overall_counts = Counts()
    direct_counts = Counts()
    indirect_counts = Counts()
    risk_matches = 0
    risk_total = 0
    failed_requests = 0
    malformed_responses = 0

    scenario_records: list[dict[str, Any]] = []
    discrepancies: list[dict[str, Any]] = []

    # 2. Evaluate all practice changes
    for ch in changes:
        cid = ch["change_id"]
        root_comp = ch["component_id"]
        ctype = ch["change_type"]

        # Independent oracle
        orc = independent_oracle(comp_ids, dependencies, root_comp, ctype)
        orc_deps = {k: v for k, v in orc.items() if v.min_hops > 0}
        orc_ids = sorted(orc_deps.keys())
        orc_direct = sum(1 for v in orc_deps.values() if v.strongest_min_hops == 1)
        orc_indirect = sum(1 for v in orc_deps.values() if v.strongest_min_hops >= 2)
        orc_max_hops = max((v.strongest_min_hops for v in orc_deps.values()), default=0)

        # Integrated API call
        status, resp_json, req_err, latency_ms = http_json(
            opener,
            "POST",
            f"{base_url}/api/v1/ps04/analyze",
            payload={"change_id": cid},
            extra_headers=post_headers,
            timeout=args.timeout,
        )

        if req_err is not None or status != 200:
            failed_requests += 1
            if req_err and "Malformed JSON" in req_err:
                malformed_responses += 1
            rec = {
                "change_id": cid,
                "root_component": root_comp,
                "change_type": ctype,
                "http_status": status,
                "latency_ms": round(latency_ms, 2),
                "request_error": req_err,
                "status": "ERROR",
            }
            scenario_records.append(rec)
            discrepancies.append(
                {
                    "change_id": cid,
                    "source": "API Request",
                    "severity": "High",
                    "details": req_err or f"HTTP {status}",
                }
            )
            continue

        inv_errors, ext = validate_analyze_response(root_comp, ctype, resp_json, dep_by_id)
        if inv_errors and not ext:
            malformed_responses += 1
            rec = {
                "change_id": cid,
                "root_component": root_comp,
                "change_type": ctype,
                "http_status": status,
                "latency_ms": round(latency_ms, 2),
                "invariant_errors": inv_errors,
                "raw_response": resp_json,
                "status": "ERROR",
            }
            scenario_records.append(rec)
            discrepancies.append(
                {
                    "change_id": cid,
                    "source": "Response Schema",
                    "severity": "High",
                    "details": "; ".join(inv_errors),
                }
            )
            continue

        api_by_id = ext["exposures_by_id"]
        all_keys = sorted(set(api_by_id.keys()) | set(orc_deps.keys()))

        mismatched_components: list[dict[str, Any]] = []
        for k in all_keys:
            p = api_by_id.get(k)
            o = orc_deps.get(k)
            if p is not None and o is not None:
                overall_counts.tp += 1
                risk_total += 1
                if p["risk"] == o.risk:
                    risk_matches += 1
                else:
                    mismatched_components.append(
                        {"component_id": k, "issue": "risk_mismatch", "api": p["risk"], "oracle": o.risk}
                    )
                if p["hops"] != o.strongest_min_hops:
                    mismatched_components.append(
                        {
                            "component_id": k,
                            "issue": "hop_mismatch",
                            "api": p["hops"],
                            "oracle_strongest_min_hops": o.strongest_min_hops,
                            "oracle_min_hops": o.min_hops,
                        }
                    )
                if o.strongest_min_hops == 1:
                    direct_counts.tp += 1
                else:
                    indirect_counts.tp += 1
            elif p is not None and o is None:
                overall_counts.fp += 1
                mismatched_components.append({"component_id": k, "issue": "false_positive"})
                if p["hops"] == 1:
                    direct_counts.fp += 1
                else:
                    indirect_counts.fp += 1
            elif p is None and o is not None:
                overall_counts.fn += 1
                mismatched_components.append({"component_id": k, "issue": "false_negative"})
                if o.strongest_min_hops == 1:
                    direct_counts.fn += 1
                else:
                    indirect_counts.fn += 1

        oracle_agrees = (
            ext["exposed_ids"] == orc_ids
            and ext["direct_count"] == orc_direct
            and ext["indirect_count"] == orc_indirect
            and ext["max_hops"] == orc_max_hops
            and not mismatched_components
        )
        scenario_pass = oracle_agrees and not inv_errors

        if not scenario_pass:
            discrepancies.append(
                {
                    "change_id": cid,
                    "source": "Oracle/Invariant Comparison",
                    "severity": "Medium" if not inv_errors else "High",
                    "invariant_errors": inv_errors,
                    "mismatched_components": mismatched_components,
                }
            )

        rec = {
            "change_id": cid,
            "root_component": root_comp,
            "change_type": ctype,
            "http_status": status,
            "latency_ms": round(latency_ms, 2),
            "expected_exposed_ids": orc_ids,
            "actual_exposed_ids": ext["exposed_ids"],
            "expected_direct": orc_direct,
            "actual_direct": ext["direct_count"],
            "expected_indirect": orc_indirect,
            "actual_indirect": ext["indirect_count"],
            "expected_max_hops": orc_max_hops,
            "actual_max_hops": ext["max_hops"],
            "risk_distribution": ext["risk_distribution"],
            "critical_path": ext["critical_path"],
            "uncertain_edges_in_paths": ext["uncertain_edges_in_paths"],
            "limitations_count": len(ext["limitations"]),
            "limitations": ext["limitations"],
            "dataset_warnings_count": ds_summary.get("warnings_count", len(warnings)),
            "oracle_agreement": oracle_agrees,
            "invariant_errors": inv_errors,
            "mismatched_components": mismatched_components,
            "status": "PASS" if scenario_pass else "DISCREPANCY",
            "raw_response": resp_json,
        }
        scenario_records.append(rec)

    # 3. Phase 6: Determinism checks
    det_ids = [s.strip() for s in args.determinism_scenarios.split(",") if s.strip()]
    det_results: list[dict[str, Any]] = []
    for cid in det_ids:
        runs: list[dict[str, Any]] = []
        errors_det: list[str] = []
        for _ in range(args.determinism_runs):
            st, rjson, rerr, _ = http_json(
                opener,
                "POST",
                f"{base_url}/api/v1/ps04/analyze",
                payload={"change_id": cid},
                extra_headers=post_headers,
                timeout=args.timeout,
            )
            if rerr or st != 200 or not isinstance(rjson, dict):
                errors_det.append(rerr or f"HTTP {st}")
            else:
                runs.append(normalize_for_determinism(rjson))

        identical = len(runs) == args.determinism_runs and all(r == runs[0] for r in runs[1:])
        det_results.append(
            {
                "change_id": cid,
                "runs": args.determinism_runs,
                "identical": identical,
                "errors": errors_det,
            }
        )

    # 4. Aggregate metrics
    total_scenarios = len(scenario_records)
    passed_scenarios = sum(1 for r in scenario_records if r["status"] == "PASS")
    zero_impact_scenarios = sum(
        1 for r in scenario_records if r.get("actual_direct") == 0 and r.get("actual_indirect") == 0
    )
    direct_only_scenarios = sum(
        1 for r in scenario_records if (r.get("actual_direct") or 0) > 0 and r.get("actual_indirect") == 0
    )
    multi_hop_scenarios = sum(1 for r in scenario_records if (r.get("actual_indirect") or 0) > 0)
    uncertainty_scenarios = sum(
        1 for r in scenario_records if (r.get("risk_distribution", {}).get("Uncertain") or 0) > 0
    )

    aggregates = {
        "total_scenarios": total_scenarios,
        "passed_scenarios": passed_scenarios,
        "scenario_agreement_rate": round(passed_scenarios / total_scenarios, 6) if total_scenarios else 0.0,
        "failed_requests": failed_requests,
        "malformed_responses": malformed_responses,
        "overall_structural_exposure_cat_a": overall_counts.to_dict(),
        "direct_exposure_cat_a": direct_counts.to_dict(),
        "indirect_exposure_cat_a": indirect_counts.to_dict(),
        "risk_agreement_cat_b": {
            "matches": risk_matches,
            "total": risk_total,
            "rate": round(risk_matches / risk_total, 6) if risk_total else 1.0,
        },
        "scenario_categories": {
            "zero_impact": zero_impact_scenarios,
            "direct_only": direct_only_scenarios,
            "multi_hop": multi_hop_scenarios,
            "involving_uncertainty": uncertainty_scenarios,
        },
        "determinism_cat_c": {
            "scenarios_tested": len(det_results),
            "all_identical": all(d["identical"] for d in det_results),
            "details": det_results,
        },
        "actual_outage_prediction_cat_d": "NOT_EVALUATED (no real-world outage ground truth in dataset; R6 simulated structural exposure only)",
    }

    # 5. Write benchmark_results.json
    results_payload = {
        "metadata": {
            "base_url": base_url,
            "dataset_summary": ds_summary,
            "workbook_path": ds_json.get("workbook_path"),
        },
        "aggregates": aggregates,
        "discrepancies": discrepancies,
        "scenarios": scenario_records,
    }
    (out_dir / "benchmark_results.json").write_text(
        json.dumps(results_payload, indent=2) + "\n", encoding="utf-8"
    )

    # 6. Write benchmark_scenarios.csv
    csv_path = out_dir / "benchmark_scenarios.csv"
    with csv_path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(
            [
                "change_id",
                "root_component",
                "change_type",
                "status",
                "oracle_agreement",
                "expected_total",
                "actual_total",
                "expected_direct",
                "actual_direct",
                "expected_indirect",
                "actual_indirect",
                "expected_max_hops",
                "actual_max_hops",
                "high_risk",
                "degraded_risk",
                "uncertain_risk",
                "critical_path_risk",
                "critical_path_edges",
                "uncertain_edges_count",
                "limitations_count",
                "latency_ms",
            ]
        )
        for r in scenario_records:
            rd = r.get("risk_distribution") or {}
            cp = r.get("critical_path") or {}
            writer.writerow(
                [
                    r["change_id"],
                    r["root_component"],
                    r["change_type"],
                    r["status"],
                    r.get("oracle_agreement"),
                    len(r.get("expected_exposed_ids") or []),
                    len(r.get("actual_exposed_ids") or []),
                    r.get("expected_direct"),
                    r.get("actual_direct"),
                    r.get("expected_indirect"),
                    r.get("actual_indirect"),
                    r.get("expected_max_hops"),
                    r.get("actual_max_hops"),
                    rd.get("High"),
                    rd.get("Degraded"),
                    rd.get("Uncertain"),
                    cp.get("risk", ""),
                    "->".join(cp.get("path") or []),
                    len(r.get("uncertain_edges_in_paths") or []),
                    r.get("limitations_count"),
                    r.get("latency_ms"),
                ]
            )

    # 7. Write benchmark_summary.md
    md_lines = [
        "# PS-04 Integrated Benchmark Summary (All 36 Practice Changes)",
        "",
        f"- **API Base URL**: `{base_url}`",
        f"- **Workbook**: `{ds_json.get('workbook_path')}`",
        f"- **Dataset**: {ds_summary.get('component_count')} components, {ds_summary.get('dependency_count')} dependencies, {ds_summary.get('telemetry_count')} telemetry rows, {ds_summary.get('change_count')} practice changes, {ds_summary.get('warnings_count')} data quality warnings",
        "",
        "## Metric Categories & Ground-Truth Scope",
        "- **Category A (Structural Exposure Correctness under R1–R5)**: Evaluated against an independent Python simple-path DFS oracle over the raw components & dependencies.",
        "- **Category B (Risk-Rule Agreement under R4–R5)**: Evaluated against the independent oracle's edge and weakest-link path risk.",
        "- **Category C (Response Consistency & Invariants)**: Evaluated for summary arithmetic, path continuity, acyclicity, critical path selection, R6/uncertainty limitations, and multi-run determinism.",
        "- **Category D (Actual Outage Prediction)**: **Not evaluated** — no real-world outage ground truth exists in the dataset (per R6).",
        "",
        "## Aggregate Metrics",
        "",
        "| Metric | Category | Value |",
        "|---|---|---|",
        f"| Scenario Agreement (All 36) | A + B + C | {passed_scenarios}/{total_scenarios} ({aggregates['scenario_agreement_rate']*100:.2f}%) |",
        f"| Overall Structural Exposure (TP/FP/FN) | A | TP={overall_counts.tp}, FP={overall_counts.fp}, FN={overall_counts.fn} (P={overall_counts.precision():.4f}, R={overall_counts.recall():.4f}, F1={overall_counts.f1():.4f}) |",
        f"| Direct Exposure hop==1 (TP/FP/FN) | A | TP={direct_counts.tp}, FP={direct_counts.fp}, FN={direct_counts.fn} (P={direct_counts.precision():.4f}, R={direct_counts.recall():.4f}, F1={direct_counts.f1():.4f}) |",
        f"| Indirect Exposure hop>=2 (TP/FP/FN) | A | TP={indirect_counts.tp}, FP={indirect_counts.fp}, FN={indirect_counts.fn} (P={indirect_counts.precision():.4f}, R={indirect_counts.recall():.4f}, F1={indirect_counts.f1():.4f}) |",
        f"| Risk Tier Agreement | B | {risk_matches}/{risk_total} ({aggregates['risk_agreement_cat_b']['rate']*100:.2f}%) |",
        f"| Zero-Impact Scenarios | C | {zero_impact_scenarios} |",
        f"| Direct-Only Scenarios | C | {direct_only_scenarios} |",
        f"| Multi-Hop Scenarios | C | {multi_hop_scenarios} |",
        f"| Scenarios Involving Uncertainty | C | {uncertainty_scenarios} |",
        f"| Failed API Requests / Malformed JSON | C | {failed_requests} / {malformed_responses} |",
        f"| Determinism ({args.determinism_runs}x on {','.join(det_ids)}) | C | {'PASS (100% identical)' if aggregates['determinism_cat_c']['all_identical'] else 'FAIL'} |",
        "",
        "## Per-Scenario Results",
        "",
        "| Change | Root | Type | Exposed (Exp/Act) | Direct | Indirect | Max Hops | Risk (H/D/U) | Critical Path | Unc Edges | Status |",
        "|---|---|---|---|---|---|---|---|---|---|---|",
    ]

    for r in scenario_records:
        rd = r.get("risk_distribution") or {}
        cp = r.get("critical_path")
        cp_str = f"{cp['risk']}: {'->'.join(cp['path'])}" if cp else "None"
        md_lines.append(
            f"| {r['change_id']} | {r['root_component']} | {r['change_type']} | "
            f"{len(r.get('expected_exposed_ids') or [])}/{len(r.get('actual_exposed_ids') or [])} | "
            f"{r.get('expected_direct')}/{r.get('actual_direct')} | "
            f"{r.get('expected_indirect')}/{r.get('actual_indirect')} | "
            f"{r.get('expected_max_hops')}/{r.get('actual_max_hops')} | "
            f"{rd.get('High', '-')}/{rd.get('Degraded', '-')}/{rd.get('Uncertain', '-')} | "
            f"{cp_str} | {len(r.get('uncertain_edges_in_paths') or [])} | {r['status']} |"
        )

    md_lines.extend(["", "## Determinism Checks", ""])
    for d in det_results:
        md_lines.append(f"- `{d['change_id']}` ({d['runs']} runs): {'IDENTICAL' if d['identical'] else 'DIVERGED'} {d['errors'] or ''}")

    md_lines.extend(["", "## Discrepancies", ""])
    if not discrepancies:
        md_lines.append("None — 0 discrepancies across all 36 practice changes.")
    else:
        for disc in discrepancies:
            md_lines.append(f"- **{disc['change_id']}** ({disc['source']}, {disc['severity']}): {disc}")

    (out_dir / "benchmark_summary.md").write_text("\n".join(md_lines) + "\n", encoding="utf-8")

    print(
        f"Benchmark complete: {passed_scenarios}/{total_scenarios} scenarios PASS | "
        f"Overall TP={overall_counts.tp} FP={overall_counts.fp} FN={overall_counts.fn} F1={overall_counts.f1():.4f} | "
        f"Risk={risk_matches}/{risk_total} | Determinism={'PASS' if aggregates['determinism_cat_c']['all_identical'] else 'FAIL'}"
    )
    print(f"Outputs written to {out_dir}")
    return 0 if (passed_scenarios == total_scenarios and aggregates["determinism_cat_c"]["all_identical"]) else 2


if __name__ == "__main__":
    raise SystemExit(main())
