use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn shipped_guides_progress_and_recover() {
    let mut count = 0;
    for dir in std::fs::read_dir("examples").unwrap() {
        let path = dir.unwrap().path().join("guide.json");
        if !path.exists() {
            continue;
        }
        println!("checking {}", path.display());
        let guide: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut req = json!({"guide":guide,"facts":{}});
        let steps = guide["steps"].as_array().unwrap();
        for step in steps {
            let input = req.to_string();
            let expected = guidekit::evaluate_json(&input).unwrap();
            let result: Value = serde_json::from_str(&expected).unwrap();
            assert_eq!(result["step_id"], step["id"]);
            assert_eq!(result["instruction"], step["instruction"]);
            let mut child = Command::new(env!("CARGO_BIN_EXE_guidekit"))
                .arg("evaluate")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), expected);
            req["facts"][step["condition"].as_str().unwrap()] = json!(true);
            req["previous_step"] = step["id"].clone();
        }
        let evaluate = |r: &Value| {
            serde_json::from_str::<Value>(&guidekit::evaluate_json(&r.to_string()).unwrap())
                .unwrap()
        };
        assert_eq!(evaluate(&req)["status"], "completed");
        if steps.len() > 1 {
            req["facts"] = json!({});
            assert_eq!(evaluate(&req)["event"], "recovery");
        }
        count += 1;
    }
    assert!(count > 0);
}
