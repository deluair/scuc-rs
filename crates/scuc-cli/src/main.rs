use scuc_core::{Case, Grid, Profile};
use std::{
    env,
    fs::File,
    io::{self, BufReader},
    process::ExitCode,
};
fn file(path: &str) -> Result<BufReader<File>, String> {
    File::open(path)
        .map(BufReader::new)
        .map_err(|e| format!("{path}: {e}"))
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let json = |e: serde_json::Error| e.to_string();
    let c:Case=match args.as_slice(){
        []=>serde_json::from_reader(io::stdin().lock()).map_err(json)?,
        [path]=>serde_json::from_reader(file(path)?).map_err(json)?,
        [cmd,path] if cmd=="factors"=>{
            let grid:Grid=serde_json::from_reader(file(path)?).map_err(json)?;
            return serde_json::to_writer(io::stdout().lock(),&grid.factors()?).map_err(json)
        },
        [cmd,config,data,start,hours] if cmd=="profile"=>{
            let p:Profile=serde_json::from_reader(file(config)?).map_err(json)?;
            p.window(file(data)?,start.parse().map_err(|_|"invalid first hour")?,hours.parse().map_err(|_|"invalid duration")?)?
        },
        _=>return Err("usage: scuc-cli [CASE.json | factors GRID.json | profile CONFIG.json HOURS.csv FIRST COUNT]".into())
    };
    let r = scuc_core::solve(&c)?;
    serde_json::to_writer_pretty(io::stdout().lock(), &r).map_err(json)?;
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
