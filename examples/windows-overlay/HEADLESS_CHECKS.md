# Rebuild and isolated Windows verification

Run on Windows x64 with an existing PowerShell 7, Python 3.12, .NET Framework 4.8, and a provisioned Rust toolchain with cached Cargo dependencies. Use a new target and a new evidence directory for each run. No installation or elevated privileges are needed on the tested machine.

From the GuideKit root, this example uses separate destinations for build products and evidence.

```powershell
py -3.12 -X utf8 -B examples/windows-overlay/verify_increment.py --target target/accept-001 --out ../accept-001
```

The script rejects reused directories. It runs `build.ps1 -PlanOnly` and executes the resulting argument arrays directly, without building in the normal target directory. The ordinary local build and the verifier share the same plan. Each command folder contains the working directory, executable, argument vector, Windows command line, captured output bytes (including zero-length streams), retained-handle timestamps and exit code. Versions and compiler file hashes are recorded separately. Source and artifact manifests are compared across the run. A new .NET Framework build can have a different PE time stamp and module ID. Compare the actual artifacts used in the same run.

## What is actually tested

- The production Python observer and main loop run with a deterministic source of test requests. The executable is the freshly built `GuideAnchor.exe --verify-isolated`. This mode has no external window argument. It creates its own invisible control, registers WinEvent callbacks scoped to the fixture's PID and sends synthetic document geometry. It never reads a browser.
- The fixture can hold a real UI Automation query inside the test control's `WM_GETOBJECT` handler. Provider entry, release and return are separately timestamped. In the background case, the same single-flight verification gate used by the guide invalidates a check at one second, even though the provider continues to execute. Pending work cannot renew a lease after that deadline. This is separate from the 105 ms foreground observation lease.
- The Windows executable runs only `--stream --verify-headless`, `--measure-boards`, or `--verify-batches`. The stream check uses the real Rust child, pipe reader, Windows message pump, GDI+ geometry and premultiplied DIB. It never calls the native presentation path, never creates a visible panel and does not register raw mouse input. It scans alpha in its own DIB. Positive ink, zero ink after clear, and positive ink on recovery are directly checked. There is no test of on-screen pixels or monitor timing here.
- A reader waiting on stdout is distinct from the foreground controller. During a blocked poll the foreground loop still checks freshness and sends clear. Reacquisition needs three or more matching samples, 320 ms stability, and a 650 ms quiet period when motion was reported. A reply delayed past its lease is not fresh. An interrupted request cannot renew authority. New requests must validate the current location.
- On shutdown the sender closes its renderer first. The observer sends EOF and gives the owned helper three seconds to exit before terminating that exact process handle. The final wait and reader joins are bounded. A forced process exit does not furnish positive evidence of callback unregistration or managed thread disposal. These are explicitly marked unobserved. The fixture's raw mouse notification count is not applicable. The test does not infer browser input cleanup from it.

## Cases

| Case | Fault or control | Expected observation |
| --- | --- | --- |
| normal | Valid geometry, ordinary EOF | Clean close and individual hook/pump checks |
| quiet | stdout stays open without a line for over four seconds | Lease expires and the main loop continues until normal EOF |
| late | Provider delays a real UIA read, then returns a synthetic old location | Clear first, discard late reply, require fresh stable data |
| late-motion | A synthetic motion signal interrupts the blocked query | Immediate invalidation, no reuse of interrupted data |
| async | Background document verification outlives its deadline | The gate quarantines and discards the late result |
| close-inflight | Stop while a provider call is still outstanding | No new frame after closing, helper finishes within the grace period |
| stubborn | Child ignores EOF for longer than the grace period | Renderer already exited, owned helper terminated, reader joined |
| hang-uia | Provider does not release before forced shutdown | Bounded termination and no stale restoration |

The normal and forced cases record distinct process identities. Each Python child's initial observation is linked to its final one in the parent command log. Quote the final handle record when reporting closure. Opening observations of live processes necessarily lack an exit code. The stream child is identified by its host using the actual main module and process handle. No process is stopped by name or by searching the system for a reused PID.

This suite does not run the visible `--verify`, `--sketch`, Chrome lesson, reference study or capture-exclusion test. Old visual observations and historical lifecycle rows do not become evidence about this new build.
