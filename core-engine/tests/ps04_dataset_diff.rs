#![cfg(feature = "ps04-xlsx")]

use std::path::Path;

use wb_core_engine::ps04::diff::compare_datasets;
use wb_core_engine::ps04::{load_workbook, Component, Dependency, Strength, WorkbookData};

fn workbook(components: &[(&str, &str)], edges: &[(&str, &str, &str)]) -> WorkbookData {
    WorkbookData {
        components: components
            .iter()
            .map(|(id, version)| Component {
                component_id: (*id).into(),
                name: None,
                domain: None,
                component_type: None,
                criticality: None,
                version: Some((*version).into()),
                owner: None,
            })
            .collect(),
        dependencies: edges
            .iter()
            .map(|(id, consumer, provider)| Dependency {
                edge_id: (*id).into(),
                consumer_id: (*consumer).into(),
                provider_id: (*provider).into(),
                contract_type: None,
                strength: Strength::Unknown,
                evidence: None,
            })
            .collect(),
        telemetry: vec![],
        changes: vec![],
        rules: vec![],
    }
}

#[test]
fn detects_topology_changes_by_id_and_preserves_before_and_after() {
    let before = workbook(
        &[("B", "1"), ("A", "1"), ("X", "1")],
        &[("E2", "X", "B"), ("E1", "A", "B")],
    );
    let after = workbook(
        &[("Z", "1"), ("B", "1"), ("C", "1"), ("A", "2")],
        &[("E3", "B", "C"), ("E1", "B", "A")],
    );
    let diff = compare_datasets(&before, &after);
    assert_eq!(
        diff.components
            .added
            .iter()
            .map(|row| row.component_id.as_str())
            .collect::<Vec<_>>(),
        ["C", "Z"]
    );
    assert_eq!(diff.components.removed, [&before.components[2]]);
    assert_eq!(diff.components.changed.len(), 1);
    assert_eq!(diff.components.changed[0].before, &before.components[1]);
    assert_eq!(diff.components.changed[0].after, &after.components[3]);
    assert_eq!(diff.dependencies.added, [&after.dependencies[0]]);
    assert_eq!(diff.dependencies.removed, [&before.dependencies[0]]);
    assert_eq!(diff.dependencies.changed.len(), 1);
    assert_eq!(diff.dependencies.changed[0].before, &before.dependencies[1]);
    assert_eq!(diff.dependencies.changed[0].after, &after.dependencies[1]);
}

#[test]
#[ignore = "requires the local participant workbook in data/"]
fn reordered_workbook_and_telemetry_changes_leave_topology_unchanged() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/PS04_Before_It_Breaks.xlsx");
    let before = load_workbook(&path).unwrap();
    let mut after = load_workbook(path).unwrap();
    after.components.reverse();
    after.dependencies.reverse();
    after.telemetry.clear();
    let diff = compare_datasets(&before, &after);
    assert!(
        diff.components.added.is_empty()
            && diff.components.removed.is_empty()
            && diff.components.changed.is_empty()
    );
    assert!(
        diff.dependencies.added.is_empty()
            && diff.dependencies.removed.is_empty()
            && diff.dependencies.changed.is_empty()
    );
}
