use std::io::{self, Read};
fn run() -> Result<String, String> {
    if std::env::args().skip(1).ne(["evaluate"]) {
        return Err("usage: guidekit evaluate | runtime".into());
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
fn serve() -> io::Result<()> {
    use std::io::{BufRead, Write};
    let mut session = guidekit::runtime::Session::default();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let max = 2 * 1024 * 1024;
    loop {
        let mut bytes = Vec::new();
        if input.by_ref().take(max + 1).read_until(b'\n', &mut bytes)? == 0 {
            return Ok(());
        }
        let response = if bytes.len() as u64 > max {
            if bytes.last() != Some(&b'\n') {
                input.skip_until(b'\n')?;
            }
            serde_json::json!({"ok":false,"error":"oversize"})
        } else {
            session.handle(
                std::str::from_utf8(&bytes)
                    .unwrap_or("")
                    .trim_start_matches('\u{feff}'),
            )
        };
        writeln!(output, "{response}")?;
        output.flush()?;
    }
}
fn main() {
    if std::env::args().skip(1).eq(["runtime"]) {
        if serve().is_err() {
            std::process::exit(2)
        }
        return;
    }
    match run() {
        Ok(out) => println!("{out}"),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    }
}
