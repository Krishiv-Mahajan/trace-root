//! Select a critical path from the engine's existing exposure results.

use std::cmp::Reverse;
use std::collections::HashMap;

use serde::Serialize;

use super::{Exposure, Risk};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CriticalPath<'a> {
    pub risk: Risk,
    pub path: &'a [String],
    /// Components at this risk whose selected paths begin with this path.
    pub affected_components: Vec<&'a str>,
}

/// Rank nonempty selected paths by risk, then by the number of equally exposed
/// components sharing that path as a prefix. Break ties by more hops, then
/// lexicographic edge IDs. A change with only root exposure has no critical path.
pub fn select_critical_path(exposures: &[Exposure]) -> Option<CriticalPath<'_>> {
    let highest_risk = exposures
        .iter()
        .filter(|row| !row.path.is_empty())
        .map(|row| row.risk)
        .max()?;
    let candidates = exposures
        .iter()
        .filter(|row| row.risk == highest_risk && !row.path.is_empty());
    let mut shared = HashMap::new();
    for row in candidates.clone() {
        for length in 1..=row.path.len() {
            *shared.entry(&row.path[..length]).or_insert(0) += 1;
        }
    }
    let choice = candidates.clone().max_by_key(|row| {
        let path = row.path.as_slice();
        (shared[path], path.len(), Reverse(path))
    })?;
    let mut affected_components: Vec<_> = candidates
        .filter(|row| row.path.starts_with(&choice.path))
        .map(|row| row.component_id.as_str())
        .collect();
    affected_components.sort_unstable();

    Some(CriticalPath {
        risk: highest_risk,
        path: &choice.path,
        affected_components,
    })
}
