# Cross-surface session v1

Run `guidekit runtime`. Send one UTF-8 JSON object per line. One process owns one session. Success returns `{"ok":true,"state":...}`. Errors contain only stable codes and never echo input. No host operation is embedded in a course.

- start carries guide, session_id and now. state carries now. event carries now and event. save exports a trusted journal. restore accepts a journal and now only on a fresh process.
- Copy the latest state.binding and add kind plus the permitted payload. Bindings include v, session_id, guide_id, step_id, surface, checkpoint, seq (next expected), correlation_id and expires_at (Unix ms or null). Each acceptance consumes the exact binding. See [event schema](event-v1.schema.json).
- fact carries one exact declared fact name and boolean value. Only true advances. handoff.start and handoff.return name the declared target. They leave the source and wait for surface.enter from the requested destination with the same transfer correlation. The host must bind the receiving adapter independently.
- checkpoint is the only progress signal at a private boundary. It conveys no sensitive value. verification.request begins a new check. Only a correlated verification.success advances it. verification.failure exposes a retry without losing earlier checkpoints.
- session.pause and session.resume suspend and restore the current step without extending a deadline. session.cancel terminates. session.retry recovers from expiry or failed verification. session.replay restarts without accepting old inputs. Completed and cancelled sessions accept only replay.
- Deadlines are exclusive. The host updates state with trusted time before dispatch. Time cannot go backwards. A timeout invalidates pending responses. An expired excursion restarts at its departure checkpoint. An expired verification must be requested again.
- Scripts and event fields are closed. Send only opaque identifiers from an allowlist, never personal data, scene content, links, tokens, transcripts or secrets. A schema constrains shape; runtime validation additionally checks the active course and session. Neither replaces transport authorization.

## Wire example

[Course schema](course-v1.schema.json) and [event schema](event-v1.schema.json) use JSON Schema Draft 2020-12. The course id identifies a pinned revision. The runtime imposes a 4096 UTF-8 byte limit per instruction in addition to structural validation.

```sh
vx cargo run --locked --quiet -- runtime < docs/protocol/commands-v1.jsonl
```

[Sample commands](commands-v1.jsonl) show start → verification request → correlated success → save. A scriptless host can use the same `guidekit::runtime::Session::handle` API. For a typed host use `Runtime::start`, `binding`, `apply`, `tick`, `state`, `save` and `restore`.

Every command uses an `op` field. Start and restore are mutually exclusive. All clock fields are trusted integer Unix milliseconds. The binding is nested inside the event next to its input. Echo the complete binding from the last state, including null expiry. The checkpoint is the zero-based cursor. Session replay resets facts while retaining the monotonically increasing sequence. Sequence and correlation are opaque to consumers. Use a new session ID for each independent run.

The handoff and return inputs carry target, and create waiting and returning states respectively. Each transition requires a destination surface.enter before advancing. A five-minute deadline spans the entire excursion, including manual processing. A new five-minute deadline starts for each explicit check. The clock continues while paused. An expired attempt can be retried, never resumed. Errors do not echo requests. On a rejected event fetch state with a new trusted timestamp to see any independent timeout.

A save reply contains a journal with the trusted course, starting time, last host time and validated event history. Pass this journal in `{"op":"restore","journal":...,"now":...}` to a new process. Events are validated again, including original timestamps. Protect journals from modification and rollback in the host. The example HTTP surface cannot read, write, or upload journals. Do not log raw rejected input. Never derive authorization from knowledge of the next sequence or correlation ID.
