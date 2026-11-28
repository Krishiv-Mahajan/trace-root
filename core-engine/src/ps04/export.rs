use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use wb_core_engine::ps04::{load_workbook, ImpactGraph};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let (Some(workbook), Some(output), None) = (args.next(), args.next(), args.next()) else {
        return Err("usage: ps04-export <workbook.xlsx> <output-dir>".into());
    };
    let output = PathBuf::from(output);
    let workbook = load_workbook(workbook)?;
    let graph = ImpactGraph::new(
        workbook.components.iter().map(|c| c.component_id.as_str()),
        &workbook.dependencies,
    );

    let mut changes = Vec::new();
    for change in &workbook.changes {
        let id = change.change_id.as_str();
        if !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(format!("invalid change ID for an output filename: {id:?}").into());
        }
        let change_type = change
            .change_type
            .ok_or_else(|| format!("{id}: missing change type"))?;
        changes.push((id, graph.analyze(&change.component_id, change_type)?));
    }
    changes.sort_unstable_by_key(|(id, _)| *id);

    fs::create_dir_all(&output)?;
    let mut csv = BufWriter::new(File::create(output.join("impacts.csv"))?);
    writeln!(
        csv,
        "change_id,component_id,risk,path,hops,reason,recommendation,confidence"
    )?;
    for (id, results) in &changes {
        let mut json = BufWriter::new(File::create(output.join(format!("{id}.json")))?);
        serde_json::to_writer_pretty(&mut json, results)?;
        writeln!(json)?;
        json.flush()?;
        for result in results {
            let path = serde_json::to_string(&result.path)?;
            let confidence = result
                .confidence
                .map_or_else(String::new, |value| value.to_string());
            writeln!(
                csv,
                "{},{},{},{},{},{},{},{}",
                csv_field(id),
                csv_field(&result.component_id),
                result.risk.as_str(),
                csv_field(&path),
                result.hops,
                csv_field(&result.reason),
                csv_field(&result.recommendation),
                confidence
            )?;
        }
    }
    csv.flush()?;
    println!("Exported {} changes to {}", changes.len(), output.display());
    Ok(())
}

fn csv_field(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}
