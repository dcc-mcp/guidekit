use std::io::{self, Read};
fn run() -> Result<String, String> {
    if std::env::args().skip(1).ne(["evaluate"]) {
        return Err("usage: guidekit evaluate".into());
    }
    let mut input = String::new();
    io::stdin()
        .take(1048577)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > 1048576 {
        return Err("input exceeds 1 MiB".into());
    }
    guidekit::evaluate_json(input.trim_start_matches('\u{feff}'))
}
fn main() {
    match run() {
        Ok(out) => println!("{out}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
}
