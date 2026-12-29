# Chrome onboarding host

[Watch the recording](https://github.com/user-attachments/assets/b7fab881-ddb5-479b-b023-9c27f9105bd2) · [Recording notes](../../docs/demo/README.md)

This example gives a DCC-CUA agent a four-step guide for finding the Windows installer on GitHub. The Rust CLI evaluates the facts and emits a [GuideKit Agent Mark](../../AGENT_MARKING.md) frame. The browser host draws the note, underline, outline and arrow in a pointer-transparent shadow root. Only the agent controls navigation or clicks.

## Run the checks

From the repository root, use a Rust toolchain and Node.js 22 or later.

```sh
cargo build --locked
node --test examples/chrome-onboarding/guide.test.mjs
```

The example uses built-in Node modules. Set `GUIDEKIT_BIN` if the CLI is outside `target/debug`.

## Drive a bound Chrome window

Keep one DCC-CUA connection open. Use `start_task` with `owned_browser_launch: {browser: "chromium", profile: "isolated_new"}`, a semantic browser surface, `https://github.com` as the allowed origin and `browser_snapshot`, `browser_cdp` and `browser_navigate` methods. Bind the native task to the exact PID and HWND returned by the browser task. Report the binding before the first observation. The native task uses `pixels_only`, `get_window_state` and a separate `set_window_frame` grant. The caller manages any activation and input permissions.

Open [the GitHub search](https://github.com/search?q=dcc-mcp-desktop+org%3Adcc-mcp&type=repositories) in the isolated tab. In the agent, pass the task-call function and the two successful start results’ structured content to [session.mjs](session.mjs).

```js
import { chromeGuide } from './examples/chrome-onboarding/session.mjs';

const guide = chromeGuide(call, browser, native);
const chrome = await guide.ready();
const first = await guide.show(searchUrl, 1);
const { sample } = await guide.read(searchUrl, first);
```

`call` sends a single `{task_id, method, params}` through `dcc_cua_task_call` and returns the MCP result. Supply the exact URL of the active document as `searchUrl`. The adapter requires the same visible foreground window, one driver-owned tab, fresh observations and a link that passes a hit test. A refused action with uncertain completion stops the sequence. Never replay a click to refresh the session.

1. Match `sample.href` to the link in a fresh authorized observation. Follow it with the agent’s scoped input method. Verify the new document before showing the next step.
2. Call `show(pageUrl, index)` for steps 2–4. The host checks the visible Latest badge on the releases list and again next to the version on the release page. GitHub loads Assets lazily. The host scrolls the open Assets section into view and waits for the matching release’s `x64-setup.exe` link.
3. With Step 4 active, call `resize({x, y, width, height})` in physical desktop pixels using a frame that fits the display. Call `read` again with the prior receipt. Check the same URL and generation, advancing paint ticks and the new placement. Restore the original bounds.
4. After a verified download, pass `{path, asset}` as the third argument to `show(pageUrl, 4, download)`. The agent supplies a trusted local file and independently obtained release metadata (`name`, `url`, `size`, `digest`). The example checks the file before showing completion. It never runs it.

The CLI surface in [guide.mjs](guide.mjs) can also emit the measurement, presentation and readback expressions directly. The recording used `--demo-motion` for progressive strokes in its disposable window. Ordinary sessions follow the browser’s reduced-motion setting.

## Capture and cleanup

Use a StageCut build whose `record --help` lists [`--follow-window-resize`](https://github.com/dcc-mcp/stagecut/pull/77). The stock v0.13.0 binary requires a fixed window size. The [DCC-CUA recording grant change](https://github.com/dcc-mcp/dcc-cua/pull/685) is separate from StageCut’s window-resize support.

Start the recorder with the largest window size, after confirming the exact source, and before showing the first step. Use a new output path for each take.

```sh
stagecut record --window WINDOW_ID --follow-window-resize --cursor hidden --fps 30 --duration-ms 178000 -o take.mp4 --json
stagecut inspect take.mp4 --json
stagecut audit take.mp4 --json
```

Run the recorder independently so waiting for it cannot delay browser operations. Check the decoded video at each transition against the target receipts. A successful browser response alone cannot show that the compositor delivered a new frame. Finalize the recorder, remove the overlay with `disposeGuide()` on its host element, then call `stop_task` for the native and browser tasks on the original connection.
