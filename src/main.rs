use std::io::{self, Read};

const USAGE: &str = "usage: guidekit <evaluate|render|mark|call|stream|capabilities|schema|tools>";

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [m] => m.as_str(),
        _ => return Err(USAGE.into()),
    };
    // Discovery commands need no input.
    match mode {
        "capabilities" => {
            println!("{}", guidekit::agent_capabilities_json());
            return Ok(());
        }
        "schema" => {
            println!("{}", guidekit::agent_mark_request_schema());
            return Ok(());
        }
        "tools" => {
            println!("{}", guidekit::agent_tools_json());
            return Ok(());
        }
        "stream" => {
            return guidekit::stream::serve(io::stdin().lock(), io::stdout().lock())
                .map_err(|e| e.to_string());
        }
        "evaluate" | "render" | "mark" | "call" => {}
        _ => return Err(USAGE.into()),
    }
    let limit = guidekit::LIMITS.max_input_bytes;
    let mut input = String::new();
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_string(&mut input)
        .map_err(|e| e.to_string())?;
    if input.len() > limit {
        return Err("input exceeds 1 MiB".into());
    }
    let clean = input.trim_start_matches('\u{feff}');
    let response = match mode {
        "evaluate" => guidekit::evaluate_json(clean),
        "render" => guidekit::render_presentation_json(clean),
        "mark" => guidekit::render_agent_mark_json(clean),
        "call" => guidekit::call_agent_tool_json(clean),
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
