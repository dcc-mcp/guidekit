use std::io::{self, Read};
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [m] if m == "evaluate" || m == "render" || m == "mark" || m == "capabilities" => m.as_str(),
        [m] if m == "stream" => {
            return guidekit::stream::serve(io::stdin().lock(), io::stdout().lock())
                .map_err(|e| e.to_string());
        }
        _ => return Err("usage: guidekit <evaluate|render|mark|capabilities|stream>".into()),
    };
    if mode == "capabilities" {
        println!("{}", guidekit::agent_capabilities_json());
        return Ok(());
    }
    let mut input = String::new();
    io::stdin()
        .take(1048577)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > 1048576 {
        return Err("input exceeds 1 MiB".into());
    }
    let clean = input.trim_start_matches('\u{feff}');
    let response = match mode {
        "evaluate" => guidekit::evaluate_json(clean),
        "render" => guidekit::render_presentation_json(clean),
        "mark" => guidekit::render_agent_mark_json(clean),
        _ => unreachable!(),
    }?;
    println!("{response}");
    Ok(())
}
fn main() {
    match run() {
        Ok(()) => (),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
}
