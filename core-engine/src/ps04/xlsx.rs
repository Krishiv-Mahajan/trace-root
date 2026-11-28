use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

use calamine::{open_workbook, open_workbook_from_rs, Data, Reader, Xlsx};

use super::{
    Change, ChangeType, Component, ContractType, Dependency, Evidence, Observation, Rule, Strength,
    WorkbookData,
};

#[derive(Debug)]
pub struct ImportError(String);

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ImportError {}

/// Import the PS-04 data and the official rules from a local XLSX file.
pub fn load_workbook(path: impl AsRef<Path>) -> Result<WorkbookData, ImportError> {
    let path = path.as_ref();
    let workbook: Xlsx<_> =
        open_workbook(path).map_err(|error| ImportError(format!("{}: {error}", path.display())))?;
    read_workbook_data(workbook)
}

/// Import the PS-04 data and the official rules from raw XLSX bytes in memory.
pub fn load_workbook_from_bytes(
    bytes: &[u8],
    source_name: &str,
) -> Result<WorkbookData, ImportError> {
    if bytes.is_empty() {
        return Err(ImportError(format!("{source_name}: workbook file is empty")));
    }
    let workbook: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes))
        .map_err(|error| ImportError(format!("{source_name}: {error}")))?;
    read_workbook_data(workbook)
}

fn read_workbook_data<R: Read + Seek>(mut workbook: Xlsx<R>) -> Result<WorkbookData, ImportError> {

    let components = read_sheet(
        &mut workbook,
        "Components",
        &[
            "component_id",
            "name",
            "domain",
            "type",
            "criticality",
            "version",
            "owner",
        ],
        |row, component_id| {
            Ok(Component {
                component_id,
                name: row.text("name")?,
                domain: row.text("domain")?,
                component_type: row.text("type")?,
                criticality: row.text("criticality")?,
                version: row.text("version")?,
                owner: row.text("owner")?,
            })
        },
    )?;
    if components.is_empty() {
        return Err(ImportError(
            "Components: workbook contains no component rows".to_string(),
        ));
    }
    let component_ids: HashSet<&str> = components
        .iter()
        .map(|component| component.component_id.as_str())
        .collect();

    let dependencies = read_sheet(
        &mut workbook,
        "Dependencies",
        &[
            "edge_id",
            "consumer_id",
            "provider_id",
            "contract_type",
            "strength",
            "evidence",
        ],
        |row, edge_id| {
            let consumer_id = row.component("consumer_id", &component_ids)?;
            let provider_id = row.component("provider_id", &component_ids)?;
            if consumer_id == provider_id {
                return Err(row.error("provider_id", "self-dependency"));
            }
            Ok(Dependency {
                edge_id,
                consumer_id,
                provider_id,
                contract_type: row.choice(
                    "contract_type",
                    &[
                        ("API", ContractType::Api),
                        ("Event", ContractType::Event),
                        ("Auth", ContractType::Auth),
                        ("Data", ContractType::Data),
                    ],
                )?,
                strength: row
                    .choice(
                        "strength",
                        &[
                            ("Hard", Strength::Hard),
                            ("Soft", Strength::Soft),
                            ("Unknown", Strength::Unknown),
                        ],
                    )?
                    .unwrap_or(Strength::Unknown),
                evidence: row.choice(
                    "evidence",
                    &[
                        ("Confirmed", Evidence::Confirmed),
                        ("Observed", Evidence::Observed),
                        ("Inferred", Evidence::Inferred),
                    ],
                )?,
            })
        },
    )?;

    let telemetry = read_sheet(
        &mut workbook,
        "Telemetry",
        &[
            "observation_id",
            "timestamp",
            "consumer_id",
            "provider_id",
            "calls",
            "status",
            "latency_ms",
        ],
        |row, observation_id| {
            Ok(Observation {
                observation_id,
                edge_id: row.optional_text("edge_id")?,
                source_row: row.line,
                timestamp: row.text("timestamp")?,
                consumer_id: row.required("consumer_id")?,
                provider_id: row.required("provider_id")?,
                calls: row.number("calls")?,
                status: row.text("status")?,
                latency_ms: row.number("latency_ms")?,
            })
        },
    )?;

    let changes = read_sheet(
        &mut workbook,
        "Changes",
        &[
            "change_id",
            "component_id",
            "change_type",
            "description",
            "urgency",
        ],
        |row, change_id| {
            Ok(Change {
                change_id,
                component_id: row.component("component_id", &component_ids)?,
                change_type: row.choice(
                    "change_type",
                    &[
                        ("Unavailable", ChangeType::Unavailable),
                        ("API incompatible", ChangeType::ApiIncompatible),
                        ("Auth incompatible", ChangeType::AuthIncompatible),
                        ("Event incompatible", ChangeType::EventIncompatible),
                        ("Schema incompatible", ChangeType::SchemaIncompatible),
                    ],
                )?,
                description: row.text("description")?,
                urgency: row.text("urgency")?,
            })
        },
    )?;

    let rules = read_sheet(
        &mut workbook,
        "Rules",
        &["rule", "description"],
        |row, rule| {
            Ok(Rule {
                rule,
                description: row.text("description")?,
            })
        },
    )?;

    Ok(WorkbookData {
        components,
        dependencies,
        telemetry,
        changes,
        rules,
    })
}

fn read_sheet<R: std::io::Read + std::io::Seek, T>(
    workbook: &mut Xlsx<R>,
    name: &str,
    required_headers: &[&str],
    parse_row: impl Fn(Row<'_>, String) -> Result<T, ImportError>,
) -> Result<Vec<T>, ImportError> {
    let range = workbook
        .worksheet_range(name)
        .map_err(|error| ImportError(format!("{name}: {error}")))?;
    let mut rows = range.rows();
    let header = rows
        .next()
        .ok_or_else(|| ImportError(format!("{name}: missing header row")))?;
    let mut columns = HashMap::new();
    for (index, cell) in header.iter().enumerate() {
        if let Data::String(label) = cell {
            let label = label.trim();
            if !label.is_empty() && columns.insert(label, index).is_some() {
                return Err(ImportError(format!("{name}: duplicate header {label:?}")));
            }
        }
    }
    for &header in required_headers {
        if !columns.contains_key(header) {
            return Err(ImportError(format!("{name}: missing header {header:?}")));
        }
    }

    let mut seen = HashSet::new();
    let mut records = Vec::new();
    let first_data_row = range.start().map_or(2, |(row, _)| row as usize + 2);
    let id_column = required_headers[0];
    for (offset, cells) in rows.enumerate() {
        if cells.iter().all(is_blank) {
            continue;
        }
        let row = Row {
            sheet: name,
            line: first_data_row + offset,
            columns: &columns,
            cells,
        };
        let id = row.required(id_column)?;
        if !seen.insert(id.clone()) {
            return Err(row.error(id_column, format!("duplicate ID {id:?}")));
        }
        records.push(parse_row(row, id)?);
    }
    Ok(records)
}

fn is_blank(cell: &Data) -> bool {
    matches!(cell, Data::Empty) || matches!(cell, Data::String(s) if s.trim().is_empty())
}

struct Row<'a> {
    sheet: &'a str,
    line: usize,
    columns: &'a HashMap<&'a str, usize>,
    cells: &'a [Data],
}

impl Row<'_> {
    fn error(&self, column: &str, message: impl fmt::Display) -> ImportError {
        ImportError(format!(
            "{} row {} ({column}): {message}",
            self.sheet, self.line
        ))
    }

    fn cell(&self, column: &str) -> Option<&Data> {
        self.cells
            .get(self.columns[column])
            .filter(|cell| !is_blank(cell))
    }

    fn text(&self, column: &str) -> Result<Option<String>, ImportError> {
        match self.cell(column) {
            None => Ok(None),
            Some(Data::String(value)) => Ok(Some(value.trim().to_owned())),
            Some(_) => Err(self.error(column, "expected text")),
        }
    }

    fn optional_text(&self, column: &str) -> Result<Option<String>, ImportError> {
        if self.columns.contains_key(column) {
            self.text(column)
        } else {
            Ok(None)
        }
    }

    fn required(&self, column: &str) -> Result<String, ImportError> {
        self.text(column)?
            .ok_or_else(|| self.error(column, "missing ID"))
    }

    fn component(&self, column: &str, ids: &HashSet<&str>) -> Result<String, ImportError> {
        let id = self.required(column)?;
        if !ids.contains(id.as_str()) {
            return Err(self.error(column, format!("unknown component {id:?}")));
        }
        Ok(id)
    }

    fn number(&self, column: &str) -> Result<Option<u32>, ImportError> {
        let number = match self.cell(column) {
            None => return Ok(None),
            Some(Data::Int(value)) => u32::try_from(*value).ok(),
            Some(Data::Float(value))
                if (0.0..=f64::from(u32::MAX)).contains(value) && value.fract() == 0.0 =>
            {
                Some(*value as u32)
            }
            _ => None,
        };
        number
            .map(Some)
            .ok_or_else(|| self.error(column, "expected a nonnegative integer"))
    }

    fn choice<T: Copy>(
        &self,
        column: &str,
        options: &[(&str, T)],
    ) -> Result<Option<T>, ImportError> {
        let Some(text) = self.text(column)? else {
            return Ok(None);
        };
        options
            .iter()
            .find(|(label, _)| *label == text)
            .map(|(_, value)| Some(*value))
            .ok_or_else(|| self.error(column, format!("unsupported value {text:?}")))
    }
}
