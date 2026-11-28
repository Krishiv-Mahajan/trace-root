#![cfg(feature = "ps04-xlsx")]

use wb_core_engine::ps04::critical_path::select_critical_path;
use wb_core_engine::ps04::{Exposure, Risk};

fn exposure(id: &str, risk: Risk, path: &[&str]) -> Exposure {
    Exposure {
        component_id: id.into(),
        risk,
        path: path.iter().map(|edge| (*edge).into()).collect(),
        hops: path.len(),
        reason: String::new(),
        recommendation: String::new(),
        confidence: None,
    }
}

#[test]
fn higher_risk_outranks_more_components_at_a_lower_risk() {
    let rows = [
        exposure("root", Risk::High, &[]),
        exposure("A", Risk::Degraded, &["L01"]),
        exposure("B", Risk::Degraded, &["L01", "L02"]),
        exposure("C", Risk::High, &["L03"]),
    ];
    let selected = select_critical_path(&rows).unwrap();
    assert_eq!(selected.risk, Risk::High);
    assert_eq!(selected.path, ["L03"]);
    assert_eq!(selected.affected_components, ["C"]);
}

#[test]
fn selects_the_path_shared_by_the_most_equally_exposed_components() {
    let rows = [
        exposure("A", Risk::High, &["L01"]),
        exposure("C", Risk::High, &["L02", "L04"]),
        exposure("Z", Risk::Degraded, &["L02", "L05"]),
        exposure("B", Risk::High, &["L02"]),
    ];
    let selected = select_critical_path(&rows).unwrap();
    assert_eq!(selected.path, ["L02"]);
    assert_eq!(selected.affected_components, ["B", "C"]);
}

#[test]
fn ties_prefer_more_hops_then_lexicographic_edge_ids() {
    let mut rows = [
        exposure("B", Risk::Uncertain, &["L03", "L04"]),
        exposure("Z", Risk::Uncertain, &["L00"]),
        exposure("A", Risk::Uncertain, &["L01", "L02"]),
    ];
    assert_eq!(select_critical_path(&rows).unwrap().path, ["L01", "L02"]);
    rows.reverse();
    assert_eq!(select_critical_path(&rows).unwrap().path, ["L01", "L02"]);
}

#[test]
fn root_only_exposure_has_no_critical_path() {
    assert!(select_critical_path(&[exposure("root", Risk::High, &[])]).is_none());
    assert!(select_critical_path(&[]).is_none());
}
