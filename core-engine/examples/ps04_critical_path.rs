//! Local developer inspection of one critical-path selection per practice change.

#[cfg(not(feature = "ps04-xlsx"))]
fn main() -> std::process::ExitCode {
    eprintln!("Enable the ps04-xlsx feature to inspect critical paths.");
    std::process::ExitCode::FAILURE
}

#[cfg(feature = "ps04-xlsx")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Write};

    use wb_core_engine::ps04::critical_path::select_critical_path;
    use wb_core_engine::ps04::{load_workbook, ImpactGraph};

    let mut args = std::env::args_os().skip(1);
    let (Some(workbook_path), None) = (args.next(), args.next()) else {
        return Err("usage: ps04_critical_path <workbook.xlsx>".into());
    };
    let workbook = load_workbook(workbook_path)?;
    let graph = ImpactGraph::new(
        workbook
            .components
            .iter()
            .map(|component| component.component_id.as_str()),
        &workbook.dependencies,
    );
    let mut output = io::stdout().lock();
    for change in &workbook.changes {
        let change_type = change
            .change_type
            .ok_or_else(|| format!("{}: missing change type", change.change_id))?;
        let exposures = graph.analyze(&change.component_id, change_type)?;
        serde_json::to_writer(
            &mut output,
            &serde_json::json!({
                "change_id": change.change_id,
                "selected": select_critical_path(&exposures),
            }),
        )?;
        writeln!(output)?;
    }
    Ok(())
}
