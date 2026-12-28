# Agent marking example

This example is a host-neutral request for CUA, Agent Buddy or another screen-overlay adapter.

Build GuideKit, then run the request from the repository root.

```powershell
cargo build --locked --target-dir target
Get-Content examples\agent-mark\request.json | target\debug\guidekit.exe mark
```

The response contains an inert overlay frame. The adapter draws `items` above the observed screen while preserving `input_passthrough: true`. It must clear the frame when the user takes over or when the active step changes.

The example demonstrates a target note, a screen brush stroke and typed text using the handwriting font stack.
