use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt;

use serde::Serialize;

use super::{ChangeType, ContractType, Dependency, Evidence, Strength};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Risk {
    Uncertain,
    Degraded,
    High,
}

impl Risk {
    const STRONGEST_FIRST: [Self; 3] = [Self::High, Self::Degraded, Self::Uncertain];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Degraded => "Degraded",
            Self::Uncertain => "Uncertain",
        }
    }

    fn for_edge(edge: &Dependency) -> Self {
        match (edge.strength, edge.evidence) {
            (Strength::Hard, Some(Evidence::Confirmed | Evidence::Observed)) => Self::High,
            (Strength::Soft, Some(Evidence::Confirmed | Evidence::Observed)) => Self::Degraded,
            _ => Self::Uncertain,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Exposure {
    pub component_id: String,
    pub risk: Risk,
    pub path: Vec<String>,
    pub hops: usize,
    pub reason: String,
    pub recommendation: String,
    pub confidence: Option<f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnknownComponent(String);

impl fmt::Display for UnknownComponent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown change target {:?}", self.0)
    }
}

impl std::error::Error for UnknownComponent {}

/// Incoming edges indexed by provider, retaining the original edge IDs and direction.
pub struct ImpactGraph<'a> {
    incoming: HashMap<&'a str, Vec<&'a Dependency>>,
}

impl<'a> ImpactGraph<'a> {
    /// Build from a set of component IDs and dependencies with validated endpoints.
    pub fn new(
        component_ids: impl IntoIterator<Item = &'a str>,
        dependencies: &'a [Dependency],
    ) -> Self {
        let mut incoming: HashMap<&str, Vec<&Dependency>> = component_ids
            .into_iter()
            .map(|id| (id, Vec::new()))
            .collect();
        for edge in dependencies {
            incoming.entry(&edge.provider_id).or_default().push(edge);
        }
        for edges in incoming.values_mut() {
            edges.sort_unstable_by(|a, b| a.edge_id.cmp(&b.edge_id));
        }
        Self { incoming }
    }

    pub fn analyze(
        &self,
        target: &str,
        change: ChangeType,
    ) -> Result<Vec<Exposure>, UnknownComponent> {
        let Some((&root, _)) = self.incoming.get_key_value(target) else {
            return Err(UnknownComponent(target.to_owned()));
        };
        let mut best = BTreeMap::from([(root, Exposure {
            component_id: root.to_owned(),
            risk: Risk::High,
            path: Vec::new(),
            hops: 0,
            reason: "R5: the changed component is High. R6: simulated exposure.".into(),
            recommendation: format!("Test {root} with the proposed change in isolation and verify the rollback before rollout."),
            confidence: None,
        })]);

        // Each pass walks only edges at or above its threshold. First discovery in
        // sorted BFS gives the shortest, then lexicographically first path at that risk.
        // A fresh pass lets a shorter, weaker prefix win a tie after a bottleneck.
        for threshold in Risk::STRONGEST_FIRST {
            let mut previous = HashMap::from([(root, None)]);
            let mut queue = VecDeque::from([root]);
            while let Some(provider) = queue.pop_front() {
                for &edge in self.incoming.get(provider).into_iter().flatten() {
                    if Risk::for_edge(edge) < threshold
                        || (provider == root && !change.matches_first_hop(edge.contract_type))
                    {
                        continue;
                    }
                    let consumer = edge.consumer_id.as_str();
                    if let std::collections::hash_map::Entry::Vacant(entry) =
                        previous.entry(consumer)
                    {
                        entry.insert(Some(edge));
                        queue.push_back(consumer);
                        best.entry(consumer).or_insert_with(|| {
                            let mut path = vec![edge];
                            let mut provider = edge.provider_id.as_str();
                            while let Some(prior) = previous[provider] {
                                path.push(prior);
                                provider = &prior.provider_id;
                            }
                            path.reverse();
                            exposure(consumer, threshold, &path)
                        });
                    }
                }
            }
        }
        Ok(best.into_values().collect())
    }
}

fn exposure(component: &str, risk: Risk, path: &[&Dependency]) -> Exposure {
    let first = path[0];
    let last = path[path.len() - 1];
    let limiting = path
        .iter()
        .copied()
        .find(|edge| Risk::for_edge(edge) == risk)
        .expect("a newly ranked path has an edge at its threshold");
    let first_contract = match first.contract_type {
        Some(ContractType::Api) => "API",
        Some(ContractType::Event) => "Event",
        Some(ContractType::Auth) => "Auth",
        Some(ContractType::Data) => "Data",
        None => "unknown",
    };
    let evidence = limiting
        .evidence
        .map_or_else(|| "missing".into(), |value| format!("{value:?}"));
    let mut reason = format!(
        "R1–R2: {} relies on {} through eligible {} edge {}.",
        first.consumer_id, first.provider_id, first_contract, first.edge_id,
    );
    if path.len() > 1 {
        reason.push_str(" R3: all contract types are eligible after the first hop.");
    }
    reason.push_str(&format!(
        " R4–R5: {} ({:?} strength, {} evidence) limits the strongest eligible path to {}. R6: simulated exposure.",
        limiting.edge_id, limiting.strength, evidence, risk.as_str(),
    ));

    let check = match last.contract_type {
        Some(ContractType::Api) => "exercise API calls and check error handling",
        Some(ContractType::Event) => "replay affected events and check retry and message handling",
        Some(ContractType::Auth) => {
            "exercise token issuance and validation and check failure handling"
        }
        Some(ContractType::Data) => {
            "exercise data reads and writes and check compatibility and error handling"
        }
        None => "verify the dependency contract and exercise its failure handling",
    };
    Exposure {
        component_id: component.to_owned(),
        risk,
        path: path.iter().map(|edge| edge.edge_id.clone()).collect(),
        hops: path.len(),
        reason,
        recommendation: format!(
            "Simulate the effect on {} and test {} on edge {}: {check}.",
            last.provider_id, component, last.edge_id
        ),
        confidence: None,
    }
}
