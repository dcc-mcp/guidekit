# Contract v1

Use guidekit::evaluate_json(request: &str) -> Result<String, String> or send one UTF-8 document to guidekit evaluate on stdin (1 MiB maximum). Stdout contains one JSON object. Invalid requests return Err or CLI exit 2 with stderr.

```json
{"guide":{"id":"setup","version":1,"steps":[{"id":"open","instruction":"Open the project","condition":"project.open"}]},"facts":{"project.open":false}}
```

The first missing or false condition returns {"status":"active","step_id":"open","instruction":"Open the project"}. All true returns {"status":"completed","step_id":null}. Optional top-level previous_step names a step in this guide and adds event to the response: unchanged, advanced, recovery (earlier unsatisfied step), or completed.

Guide and step IDs and condition keys use 1–128 ASCII letters, digits, dots, hyphens or underscores. Step IDs are unique per guide. Use 1–256 ordered steps with nonblank instructions up to 4096 UTF-8 bytes. Unknown structural fields are rejected. Extra facts are ignored. Supply cumulative facts for milestones that must survive later state changes.

## Decisions

- Recompute from complete snapshots so undo, retry and reconnection do not require engine persistence. The host owns session history and observations. Missing facts fail closed.
- Keep instructions inert plain text. Hosts must not interpret text or conditions as commands. Never execute an untrusted adapter. Only reviewed adapters can map allowlisted IDs to permitted actions.
- Blender checks the exact ordered ID/condition pairs before use. Valid state changes invoke the CLI. Invalid geometry gets local recovery guidance. Speech captures a session and step token, checks the latest state and uses the same guarded operator as manual help. Never use the tutorial to authorize a sensitive action.
- Windows speech is optional and isolated from the Rust crate. No always-on audio or cloud service. Test live recognition and undo separately before production deployment.

Blender requires each intermediate state to be observed. A skipped mode pauses progress until the user returns to it. Every assisted operation requires a fresh CLI result matching the active step and geometry. A missing, timed-out, failed or inconsistent result suspends assistance and cancels pending speech. The next evaluation retries after two seconds without replaying input.
