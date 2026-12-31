use std::{io, process::ExitCode};
fn run() -> Result<(), String> {
    let c: scuc_core::Case =
        serde_json::from_reader(io::stdin().lock()).map_err(|e| e.to_string())?;
    let r = scuc_core::solve(&c)?;
    serde_json::to_writer_pretty(io::stdout().lock(), &r).map_err(|e| e.to_string())?;
    println!();
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
