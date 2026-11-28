//! Dataset input for the PS-04 simulation.

pub mod diagnostics;
mod impact;
pub mod inference;
pub mod telemetry;
mod xlsx;

pub mod critical_path;

pub use impact::{Exposure, ImpactGraph, Risk, UnknownComponent};
pub use xlsx::{load_workbook, load_workbook_from_bytes, ImportError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContractType {
    Api,
    Event,
    Auth,
    Data,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    Hard,
    Soft,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    Confirmed,
    Observed,
    Inferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeType {
    Unavailable,
    ApiIncompatible,
    AuthIncompatible,
    EventIncompatible,
    SchemaIncompatible,
}

impl ChangeType {
    /// R2. A blank contract can be followed for an unavailable service.
    pub fn matches_first_hop(self, contract: Option<ContractType>) -> bool {
        let required = match self {
            Self::Unavailable => return true,
            Self::ApiIncompatible => ContractType::Api,
            Self::AuthIncompatible => ContractType::Auth,
            Self::EventIncompatible => ContractType::Event,
            Self::SchemaIncompatible => ContractType::Data,
        };
        contract == Some(required)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Component {
    pub component_id: String,
    pub name: Option<String>,
    pub domain: Option<String>,
    pub component_type: Option<String>,
    pub criticality: Option<String>,
    pub version: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Dependency {
    pub edge_id: String,
    pub consumer_id: String,
    pub provider_id: String,
    pub contract_type: Option<ContractType>,
    pub strength: Strength,
    pub evidence: Option<Evidence>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Observation {
    pub observation_id: String,
    pub edge_id: Option<String>,
    /// One-based row number in the Telemetry worksheet.
    pub source_row: usize,
    /// Local workbook time (IST).
    pub timestamp: Option<String>,
    pub consumer_id: String,
    pub provider_id: String,
    pub calls: Option<u32>,
    pub status: Option<String>,
    pub latency_ms: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub change_id: String,
    pub component_id: String,
    pub change_type: Option<ChangeType>,
    pub description: Option<String>,
    pub urgency: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rule {
    pub rule: String,
    pub description: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct WorkbookData {
    pub components: Vec<Component>,
    pub dependencies: Vec<Dependency>,
    pub telemetry: Vec<Observation>,
    pub changes: Vec<Change>,
    pub rules: Vec<Rule>,
}

impl WorkbookData {
    /// R1. Incoming dependency edges lead from a changed provider to its consumers.
    pub fn incoming_dependencies<'a>(
        &'a self,
        provider_id: &'a str,
    ) -> impl Iterator<Item = &'a Dependency> + 'a {
        self.dependencies
            .iter()
            .filter(move |edge| edge.provider_id == provider_id)
    }
}

pub mod diff;
