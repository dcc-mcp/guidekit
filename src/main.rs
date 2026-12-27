use std::io::{self, Read};
fn run() -> Result<String, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [m] if m == "evaluate" || m == "render" => m.as_str(),
        _ => return Err("usage: guidekit <evaluate|render>".into()),
    };
    let mut input = String::new();
    io::stdin()
        .take(1048577)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > 1048576 {
        return Err("input exceeds 1 MiB".into());
    }
    let clean = input.trim_start_matches('\u{feff}');
    match mode {
        "evaluate" => guidekit::evaluate_json(clean),
        "render" => guidekit::render_presentation_json(clean),
        _ => unreachable!(),
    }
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
