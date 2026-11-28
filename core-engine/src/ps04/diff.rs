//! Compare declared topology across PS-04 workbook versions.

use std::collections::BTreeMap;

use super::{Component, Dependency, WorkbookData};

#[derive(Debug, PartialEq, Eq)]
pub struct Updated<'a, T> {
    pub before: &'a T,
    pub after: &'a T,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RecordDiff<'a, T> {
    pub added: Vec<&'a T>,
    pub removed: Vec<&'a T>,
    pub changed: Vec<Updated<'a, T>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DatasetDiff<'a> {
    pub components: RecordDiff<'a, Component>,
    pub dependencies: RecordDiff<'a, Dependency>,
}

/// Compare imported topology by stable ID. Each result list is sorted by ID.
/// Workbook imports validate unique IDs. Worksheet order and telemetry are ignored.
pub fn compare_datasets<'a>(before: &'a WorkbookData, after: &'a WorkbookData) -> DatasetDiff<'a> {
    DatasetDiff {
        components: compare(&before.components, &after.components, |row| {
            &row.component_id
        }),
        dependencies: compare(&before.dependencies, &after.dependencies, |row| {
            &row.edge_id
        }),
    }
}

fn compare<'a, T: PartialEq>(
    before: &'a [T],
    after: &'a [T],
    id: impl Fn(&T) -> &str,
) -> RecordDiff<'a, T> {
    let mut remaining: BTreeMap<_, _> = before.iter().map(|row| (id(row), row)).collect();
    let after: BTreeMap<_, _> = after.iter().map(|row| (id(row), row)).collect();
    let mut added = Vec::new();
    let mut changed = Vec::new();
    for (id, after) in after {
        match remaining.remove(id) {
            Some(before) if before != after => changed.push(Updated { before, after }),
            Some(_) => {}
            None => added.push(after),
        }
    }
    RecordDiff {
        added,
        removed: remaining.into_values().collect(),
        changed,
    }
}
