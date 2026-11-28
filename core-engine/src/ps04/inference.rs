//! Candidate links supported by telemetry for pairs missing from declared topology.

use std::collections::{BTreeMap, HashSet};

use super::telemetry::{DependencyLookup, LinkIssue};
use super::{ContractType, Evidence, Observation, Strength, WorkbookData};

#[derive(Debug, PartialEq, Eq)]
pub struct InferredLink<'a> {
    pub consumer_id: &'a str,
    pub provider_id: &'a str,
    pub evidence: Evidence,
    pub strength: Strength,
    pub contract_type: Option<ContractType>,
    /// Qualifying telemetry records in worksheet order, including their source rows.
    pub observations: Vec<&'a Observation>,
}

impl WorkbookData {
    /// Find undeclared pairs between known components with at least one successful call.
    /// Ambiguous and conflicting references stay unresolved. Candidates leave declared
    /// dependencies intact and carry unknown strength and contract type.
    pub fn inferred_links(&self) -> Vec<InferredLink<'_>> {
        let components: HashSet<_> = self
            .components
            .iter()
            .map(|c| c.component_id.as_str())
            .collect();
        let lookup = DependencyLookup::new(&self.dependencies);
        let mut candidates: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in &self.telemetry {
            let consumer = row.consumer_id.as_str();
            let provider = row.provider_id.as_str();
            if consumer != provider
                && components.contains(consumer)
                && components.contains(provider)
                && row.calls.is_some_and(|count| count > 0)
                && row.status.as_deref() == Some("OK")
                && lookup.resolve(row) == Err(LinkIssue::UndeclaredPair)
            {
                candidates
                    .entry((consumer, provider))
                    .or_default()
                    .push(row);
            }
        }

        candidates
            .into_iter()
            .map(|((consumer_id, provider_id), mut observations)| {
                observations.sort_by_key(|row| row.source_row);
                InferredLink {
                    consumer_id,
                    provider_id,
                    evidence: Evidence::Inferred,
                    strength: Strength::Unknown,
                    contract_type: None,
                    observations,
                }
            })
            .collect()
    }
}
