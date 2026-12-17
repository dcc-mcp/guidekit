# GuideKit runtime and surfaces

The Rust library owns progress. A host supplies a reviewed course, a non-secret opaque session ID, trusted Unix milliseconds and typed events. The same input produces the same snapshot. The library has no clock, transport, files, model, UI, speech or product dependencies. The original evaluate_json and guidekit evaluate remain stateless and compatible.

## Boundaries

1. Load an immutable v1 course. A step names an opaque surface, instruction (plain text or SDK key/defaultText), action kind, and where applicable an anchor, condition or destination. No selectors, expressions, executable code, credential fields or URLs. A single external excursion must return to its source. A course always ends in independent verification.
2. Runtime selects one step. The adapter receives an instruction and an event binding, never a command to execute. One host serializes requests. Rejected events do not mutate progress. The host advances the clock independently so stale attempts expire.
3. The host explicitly registers a SurfaceAdapter by exact ID. It owns observe, resolveAnchor, present, focus, openExternal, returnTo and verify. Each capability must be implemented and allowed by the host. A missing surface or anchor blocks progress. Only a user gesture may change focus, open a destination, return or request verification. Display text is inert. Observations report one approved boolean. Verification must measure the current attempt. Focus, configuration and ordinary facts cannot attest to connection.
4. At a private step the adapter detaches guidance and stops observation, input collection and automation. A separate host control can report only that the person left the private step. There is no credential entry in these examples. Completion requires separate verification after return.

## Persistence and recovery

Only the host holds a trusted journal. Restore reconstructs state by replaying validated events against the original course. Never trust a journal supplied by a page or allow an older checkpoint to replace a live runtime. Persist the latest version atomically and keep a single writer per session. Correlation identifiers order events; they are not authentication. Use an authenticated transport and independently bind each sender when crossing real application boundaries.

The examples use the same JSONL executable, small loopback bridge and web adapter registry. Course selection and asset paths are fixed by the launcher. Reloading the page resumes the local session. Replaying explicitly resets observations and invalidates old bindings. The sample bridge is for isolated local practice, not a network service.

See [protocol](../protocol/cross-surface-session.md).

## Adapter implementation

The host and view ports are specified in [adapter.d.ts](../../examples/shared/adapter.d.ts). A surface ID maps to a trusted host instance. The host validates each kind and anchor independently of the data file. activate is a user gesture, observe is a separate boolean read. The DOM side resolves existing controls, presents plain text via the SDK and focuses controls only following interaction. Missing controls do not advance.

- [session.mjs](../../examples/shared/session.mjs) accepts a runtime.send(command) transport that returns the unwrapped Rust state. It serializes intents, rechecks bindings before side effects and verifies correlated receipts. It has no Node imports.
- [runtime.mjs](../../examples/shared/runtime.mjs) adapts a single local Rust process. [server.mjs](../../examples/shared/server.mjs) serves only a fixed asset map and one session API on a random IPv4 loopback port. The page can request actions, not load courses, execute commands or submit a successful verdict.
- [view.mjs](../../examples/shared/view.mjs) renders the current state. It consumes a narrow createGuideKit factory. The loader can serve the original JS SDK or a compiled TypeScript dist. The SDK controls presentation only. Focus and visibility events never issue a verification.
- The client and WeCom hosts supply control capabilities and sample data. A real provider must authenticate its target, enforce its own permissions, bound the wait for verification and accept only a new receipt for the current binding.

The loopback bridge is not a trust boundary against local processes. It runs inert practice controls only. Do not expose real host capabilities through this demo server.
