#![cfg(feature = "ps04-xlsx")]

//! Independent Rules-Based Validation & Benchmark for PS-04 (R1–R6).
//!
//! This test suite implements a completely independent, simple-path DFS reference
//! evaluator directly from the official PS-04 rules (R1–R5) without calling
//! `ps04::ImpactGraph` to generate expected answers.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use wb_core_engine::ps04::{
    load_workbook, ChangeType, ContractType, Dependency, Evidence, Exposure, ImpactGraph, Risk,
    Strength, WorkbookData,
};

// ---------------------------------------------------------------------------
// Independent Reference Oracle (Simple-Path DFS from R1–R5)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct OracleExposure {
    component_id: String,
    risk: Risk,
    min_hops: usize,
    strongest_min_hops: usize,
}

fn oracle_edge_risk(edge: &Dependency) -> Risk {
    // R4: Hard confirmed/observed = High; Unknown or Inferred = Uncertain; Soft confirmed/observed = Degraded.
    match (edge.strength, edge.evidence) {
        (Strength::Hard, Some(Evidence::Confirmed | Evidence::Observed)) => Risk::High,
        (Strength::Soft, Some(Evidence::Confirmed | Evidence::Observed)) => Risk::Degraded,
        _ => Risk::Uncertain,
    }
}

fn oracle_first_hop_eligible(change: ChangeType, contract: Option<ContractType>) -> bool {
    // R2: Unavailable affects all first-hop contract types. Incompatible affects matching type only.
    match change {
        ChangeType::Unavailable => true,
        ChangeType::ApiIncompatible => contract == Some(ContractType::Api),
        ChangeType::AuthIncompatible => contract == Some(ContractType::Auth),
        ChangeType::EventIncompatible => contract == Some(ContractType::Event),
        ChangeType::SchemaIncompatible => contract == Some(ContractType::Data),
    }
}

/// Independent simple-path DFS oracle implementing R1–R5 directly over `Dependency` edges.
fn independent_oracle(
    components: &[&str],
    dependencies: &[Dependency],
    target: &str,
    change: ChangeType,
) -> BTreeMap<String, OracleExposure> {
    assert!(
        components.contains(&target),
        "target {target:?} must exist in components"
    );

    // R1: provider -> consumer
    let mut adj: HashMap<&str, Vec<&Dependency>> = HashMap::new();
    for dep in dependencies {
        adj.entry(dep.provider_id.as_str()).or_default().push(dep);
    }

    let mut best: BTreeMap<String, OracleExposure> = BTreeMap::new();
    // R5: root is High at hops = 0
    best.insert(
        target.to_string(),
        OracleExposure {
            component_id: target.to_string(),
            risk: Risk::High,
            min_hops: 0,
            strongest_min_hops: 0,
        },
    );

    let mut visited_on_path: HashSet<&str> = HashSet::new();
    visited_on_path.insert(target);

    #[allow(clippy::too_many_arguments)]
    fn dfs<'a>(
        current: &'a str,
        hops: usize,
        path_risk: Option<Risk>,
        change: ChangeType,
        adj: &HashMap<&'a str, Vec<&'a Dependency>>,
        visited_on_path: &mut HashSet<&'a str>,
        best: &mut BTreeMap<String, OracleExposure>,
    ) {
        let Some(edges) = adj.get(current) else {
            return;
        };
        for &edge in edges {
            // R2 at hop 1; R3 at hop >= 2
            if hops == 0 && !oracle_first_hop_eligible(change, edge.contract_type) {
                continue;
            }
            let next = edge.consumer_id.as_str();
            // R5: cycles must terminate
            if !visited_on_path.insert(next) {
                continue;
            }

            let erisk = oracle_edge_risk(edge);
            // R5: path risk is weakest link
            let next_path_risk = Some(match path_risk {
                Some(r) => r.min(erisk),
                None => erisk,
            });
            let next_hops = hops + 1;
            let r = next_path_risk.unwrap();

            best.entry(next.to_string())
                .and_modify(|existing| {
                    existing.min_hops = existing.min_hops.min(next_hops);
                    // R5: strongest path wins
                    if r > existing.risk {
                        existing.risk = r;
                        existing.strongest_min_hops = next_hops;
                    } else if r == existing.risk {
                        existing.strongest_min_hops = existing.strongest_min_hops.min(next_hops);
                    }
                })
                .or_insert(OracleExposure {
                    component_id: next.to_string(),
                    risk: r,
                    min_hops: next_hops,
                    strongest_min_hops: next_hops,
                });

            dfs(
                next,
                next_hops,
                next_path_risk,
                change,
                adj,
                visited_on_path,
                best,
            );
            visited_on_path.remove(next);
        }
    }

    dfs(
        target,
        0,
        None,
        change,
        &adj,
        &mut visited_on_path,
        &mut best,
    );
    best
}

// ---------------------------------------------------------------------------
// Rule Compliance Validator
// ---------------------------------------------------------------------------

fn validate_rule_compliance(
    target: &str,
    change: ChangeType,
    dependencies: &[Dependency],
    exposures: &[Exposure],
) -> Result<(), String> {
    let by_edge_id: HashMap<&str, &Dependency> = dependencies
        .iter()
        .map(|d| (d.edge_id.as_str(), d))
        .collect();

    let root = exposures
        .iter()
        .find(|e| e.component_id == target)
        .ok_or_else(|| format!("missing root exposure for {target}"))?;

    if root.risk != Risk::High || root.hops != 0 || !root.path.is_empty() {
        return Err(format!("invalid root exposure: {root:?}"));
    }

    for exp in exposures {
        if exp.component_id == target {
            continue;
        }
        if exp.hops == 0 || exp.hops != exp.path.len() {
            return Err(format!(
                "invalid hops/path length for {}: hops={}, path={:?}",
                exp.component_id, exp.hops, exp.path
            ));
        }

        let mut curr = target;
        let mut seen_nodes = HashSet::from([curr]);
        let mut weakest = Risk::High;

        for (idx, edge_id) in exp.path.iter().enumerate() {
            let edge = by_edge_id
                .get(edge_id.as_str())
                .ok_or_else(|| format!("unknown edge_id {edge_id:?}"))?;

            if edge.provider_id != curr {
                return Err(format!(
                    "broken path continuity on {edge_id}: expected provider {curr}, got {}",
                    edge.provider_id
                ));
            }
            if idx == 0 && !oracle_first_hop_eligible(change, edge.contract_type) {
                return Err(format!(
                    "R2 violation: first-hop edge {edge_id} contract {:?} ineligible for {change:?}",
                    edge.contract_type
                ));
            }
            if !seen_nodes.insert(edge.consumer_id.as_str()) {
                return Err(format!(
                    "R5 cycle violation on path {:?} at {}",
                    exp.path, edge.consumer_id
                ));
            }
            weakest = weakest.min(oracle_edge_risk(edge));
            curr = edge.consumer_id.as_str();
        }

        if curr != exp.component_id {
            return Err(format!(
                "path ends at {curr}, expected {}",
                exp.component_id
            ));
        }
        if exp.risk != weakest {
            return Err(format!(
                "R5 weakest-link violation for {}: got {:?}, expected {:?}",
                exp.component_id, exp.risk, weakest
            ));
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Metrics Helpers
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Counts {
    tp: usize,
    fp: usize,
    fn_: usize,
}

impl Counts {
    fn precision(&self) -> f64 {
        if self.tp + self.fp == 0 {
            1.0
        } else {
            self.tp as f64 / (self.tp + self.fp) as f64
        }
    }

    fn recall(&self) -> f64 {
        if self.tp + self.fn_ == 0 {
            1.0
        } else {
            self.tp as f64 / (self.tp + self.fn_) as f64
        }
    }

    fn f1(&self) -> f64 {
        let p = self.precision();
        let r = self.recall();
        if p + r == 0.0 {
            0.0
        } else {
            2.0 * p * r / (p + r)
        }
    }
}

fn dep(
    id: &str,
    consumer: &str,
    provider: &str,
    contract: Option<ContractType>,
    strength: Strength,
    evidence: Option<Evidence>,
) -> Dependency {
    Dependency {
        edge_id: id.into(),
        consumer_id: consumer.into(),
        provider_id: provider.into(),
        contract_type: contract,
        strength,
        evidence,
    }
}

// ---------------------------------------------------------------------------
// Synthetic Rule-Validation Unit Tests
// ---------------------------------------------------------------------------

#[test]
fn oracle_validates_dependency_direction_and_disconnected_targets() {
    // R1: consumer relies on provider; changing consumer does NOT expose provider.
    let deps = [dep(
        "E1",
        "consumer",
        "provider",
        Some(ContractType::Api),
        Strength::Hard,
        Some(Evidence::Confirmed),
    )];
    let comps = ["consumer", "provider", "isolated"];
    let graph = ImpactGraph::new(comps, &deps);

    let exp_consumer = graph.analyze("consumer", ChangeType::Unavailable).unwrap();
    let orc_consumer = independent_oracle(&comps, &deps, "consumer", ChangeType::Unavailable);
    assert_eq!(exp_consumer.len(), 1);
    assert_eq!(orc_consumer.len(), 1);
    validate_rule_compliance("consumer", ChangeType::Unavailable, &deps, &exp_consumer).unwrap();

    let exp_isolated = graph.analyze("isolated", ChangeType::Unavailable).unwrap();
    let orc_isolated = independent_oracle(&comps, &deps, "isolated", ChangeType::Unavailable);
    assert_eq!(exp_isolated.len(), 1);
    assert_eq!(orc_isolated.len(), 1);
}

#[test]
fn oracle_validates_hard_soft_unknown_and_evidence_semantics() {
    let deps = [
        dep(
            "E_HARD_CONF",
            "c_high",
            "root",
            Some(ContractType::Api),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        dep(
            "E_SOFT_OBS",
            "c_deg",
            "root",
            Some(ContractType::Api),
            Strength::Soft,
            Some(Evidence::Observed),
        ),
        dep(
            "E_HARD_INF",
            "c_unc1",
            "root",
            Some(ContractType::Api),
            Strength::Hard,
            Some(Evidence::Inferred),
        ),
        dep(
            "E_UNK_CONF",
            "c_unc2",
            "root",
            Some(ContractType::Api),
            Strength::Unknown,
            Some(Evidence::Confirmed),
        ),
    ];
    let comps = ["root", "c_high", "c_deg", "c_unc1", "c_unc2"];
    let graph = ImpactGraph::new(comps, &deps);
    let prod = graph.analyze("root", ChangeType::ApiIncompatible).unwrap();
    let orc = independent_oracle(&comps, &deps, "root", ChangeType::ApiIncompatible);

    validate_rule_compliance("root", ChangeType::ApiIncompatible, &deps, &prod).unwrap();
    assert_eq!(orc["c_high"].risk, Risk::High);
    assert_eq!(orc["c_deg"].risk, Risk::Degraded);
    assert_eq!(orc["c_unc1"].risk, Risk::Uncertain);
    assert_eq!(orc["c_unc2"].risk, Risk::Uncertain);
    for e in &prod {
        assert_eq!(e.risk, orc[&e.component_id].risk);
    }
}

#[test]
fn oracle_validates_first_hop_contract_matching_and_r3_multihop_relaxation() {
    let deps = [
        dep(
            "E1",
            "mid",
            "root",
            Some(ContractType::Data),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        dep(
            "E2",
            "leaf",
            "mid",
            Some(ContractType::Event),
            Strength::Soft,
            Some(Evidence::Observed),
        ),
        dep(
            "E_WRONG",
            "blocked",
            "root",
            Some(ContractType::Api),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
    ];
    let comps = ["root", "mid", "leaf", "blocked"];
    let graph = ImpactGraph::new(comps, &deps);

    let prod = graph
        .analyze("root", ChangeType::SchemaIncompatible)
        .unwrap();
    let orc = independent_oracle(&comps, &deps, "root", ChangeType::SchemaIncompatible);

    validate_rule_compliance("root", ChangeType::SchemaIncompatible, &deps, &prod).unwrap();
    let prod_ids: BTreeSet<_> = prod.iter().map(|e| e.component_id.as_str()).collect();
    let orc_ids: BTreeSet<_> = orc.keys().map(|s| s.as_str()).collect();
    assert_eq!(prod_ids, BTreeSet::from(["root", "mid", "leaf"]));
    assert_eq!(prod_ids, orc_ids);
}

#[test]
fn oracle_validates_cycles_converging_paths_and_duplicate_edges() {
    // Diamond + cycle + duplicate edges between same pair
    let deps = [
        dep(
            "E1_WEAK",
            "b",
            "root",
            Some(ContractType::Api),
            Strength::Soft,
            Some(Evidence::Observed),
        ),
        dep(
            "E2_STRONG",
            "c",
            "b",
            Some(ContractType::Data),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        dep(
            "E3_STRONG",
            "d",
            "root",
            Some(ContractType::Api),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        dep(
            "E4_STRONG",
            "c",
            "d",
            Some(ContractType::Event),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        // Cycle back to root
        dep(
            "E5_CYCLE",
            "root",
            "c",
            Some(ContractType::Auth),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
        // Duplicate edge between root and b (stronger)
        dep(
            "E6_DUP_STRONG",
            "b",
            "root",
            Some(ContractType::Api),
            Strength::Hard,
            Some(Evidence::Confirmed),
        ),
    ];
    let comps = ["root", "b", "c", "d"];
    let graph = ImpactGraph::new(comps, &deps);

    let prod = graph.analyze("root", ChangeType::Unavailable).unwrap();
    let orc = independent_oracle(&comps, &deps, "root", ChangeType::Unavailable);

    validate_rule_compliance("root", ChangeType::Unavailable, &deps, &prod).unwrap();
    for e in &prod {
        assert_eq!(e.risk, orc[&e.component_id].risk);
        assert_eq!(orc[&e.component_id].risk, Risk::High);
    }
}

// ---------------------------------------------------------------------------
// Official Workbook 36-Scenario Benchmark & Rule Compliance Check
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn benchmark_36_practice_changes_against_independent_oracle() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let data: WorkbookData = load_workbook(path).expect("load official PS-04 workbook");
    let comp_ids: Vec<&str> = data
        .components
        .iter()
        .map(|c| c.component_id.as_str())
        .collect();

    let graph = ImpactGraph::new(comp_ids.iter().copied(), &data.dependencies);

    let mut overall = Counts::default();
    let mut direct = Counts::default();
    let mut indirect = Counts::default();
    let mut risk_matches = 0usize;
    let mut risk_total = 0usize;
    let mut rule_failures = Vec::new();

    for ch in &data.changes {
        let ct = ch
            .change_type
            .expect("practice change must have change_type");
        let prod = graph
            .analyze(&ch.component_id, ct)
            .expect("target component must exist");
        if let Err(err) = validate_rule_compliance(&ch.component_id, ct, &data.dependencies, &prod)
        {
            rule_failures.push(format!("{}: {err}", ch.change_id));
        }

        let orc = independent_oracle(&comp_ids, &data.dependencies, &ch.component_id, ct);

        // Compare dependent components (excluding root hops == 0)
        let prod_deps: BTreeMap<&str, &Exposure> = prod
            .iter()
            .filter(|e| e.hops > 0)
            .map(|e| (e.component_id.as_str(), e))
            .collect();
        let orc_deps: BTreeMap<&str, &OracleExposure> = orc
            .iter()
            .filter(|(_, o)| o.min_hops > 0)
            .map(|(k, v)| (k.as_str(), v))
            .collect();

        let all_keys: BTreeSet<&str> = prod_deps
            .keys()
            .copied()
            .chain(orc_deps.keys().copied())
            .collect();

        for k in all_keys {
            match (prod_deps.get(k), orc_deps.get(k)) {
                (Some(p), Some(o)) => {
                    overall.tp += 1;
                    risk_total += 1;
                    if p.risk == o.risk {
                        risk_matches += 1;
                    }
                    if o.min_hops == 1 {
                        direct.tp += 1;
                    } else {
                        indirect.tp += 1;
                    }
                }
                (Some(p), None) => {
                    overall.fp += 1;
                    if p.hops == 1 {
                        direct.fp += 1;
                    } else {
                        indirect.fp += 1;
                    }
                }
                (None, Some(o)) => {
                    overall.fn_ += 1;
                    if o.min_hops == 1 {
                        direct.fn_ += 1;
                    } else {
                        indirect.fn_ += 1;
                    }
                }
                (None, None) => {}
            }
        }
    }

    println!(
        "OVERALL (36 scenarios): TP={} FP={} FN={} P={:.4} R={:.4} F1={:.4}",
        overall.tp,
        overall.fp,
        overall.fn_,
        overall.precision(),
        overall.recall(),
        overall.f1()
    );
    println!(
        "DIRECT  (hop == 1)    : TP={} FP={} FN={} P={:.4} R={:.4} F1={:.4}",
        direct.tp,
        direct.fp,
        direct.fn_,
        direct.precision(),
        direct.recall(),
        direct.f1()
    );
    println!(
        "INDIRECT (hop >= 2)   : TP={} FP={} FN={} P={:.4} R={:.4} F1={:.4}",
        indirect.tp,
        indirect.fp,
        indirect.fn_,
        indirect.precision(),
        indirect.recall(),
        indirect.f1()
    );
    println!(
        "RISK TIER AGREEMENT   : {}/{} ({:.2}%)",
        risk_matches,
        risk_total,
        if risk_total == 0 {
            100.0
        } else {
            (risk_matches as f64 / risk_total as f64) * 100.0
        }
    );
    println!("RULE COMPLIANCE FAILS : {}", rule_failures.len());

    assert!(
        rule_failures.is_empty(),
        "Rule compliance failures: {rule_failures:?}"
    );
    assert_eq!(overall.fp, 0, "Unexpected false positives");
    assert_eq!(overall.fn_, 0, "Unexpected false negatives");
    assert_eq!(
        risk_matches, risk_total,
        "Risk tier mismatch with R4/R5 oracle"
    );
}
