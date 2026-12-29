# DCC Buddy download in Chrome

[![GuideKit highlights Releases](guidekit-chrome.jpg)](https://github.com/user-attachments/assets/b7fab881-ddb5-479b-b023-9c27f9105bd2)

[Watch the MP4](https://github.com/user-attachments/assets/b7fab881-ddb5-479b-b023-9c27f9105bd2) · 37.93 s · 1920 × 1080 · H.264 · 30 fps · Chinese guidance, no audio

| Time | What happens |
| --- | --- |
| 00:01 | Step 1 selects [dcc-mcp/dcc-mcp-desktop](https://github.com/dcc-mcp/dcc-mcp-desktop) in GitHub search. |
| 00:08 | Step 2 follows the repository’s Releases link. |
| 00:14 | Step 3 opens [DCC Buddy v0.1.18](https://github.com/dcc-mcp/dcc-mcp-desktop/releases/tag/v0.1.18), marked Latest during recording. |
| 00:23 | Step 4 highlights the Windows x64 setup executable in Assets. |
| 00:26 | Chrome narrows. The note moves below the same link and returns to its right when the window widens. |
| 00:31 | Chrome downloads the installer. The final note appears after the file size and SHA-256 match the published release metadata. |

The recording ends before the installer runs. For a new installation, check the [current release](https://github.com/dcc-mcp/dcc-mcp-desktop/releases/latest).

## What the recording verifies

The [browser example](../../examples/chrome-onboarding/README.md) uses GuideKit’s Rust evaluator and Agent Mark frames. The host reads live link bounds, draws a click-through layer in the tab and updates it when the page reflows. DCC-CUA handled the browser navigation, window sizing and clicks. The recording used a new Chrome profile and a single tab.

The same Step 4 frame stayed mounted while the content width changed from 1,057 to 705 CSS pixels and back at a device pixel ratio of 2. The link moved from x = 90 to x = 74 and back. The note and arrow followed without a new step or a replacement frame.

The Windows capture used DCC-CUA 1.36.1 and a local StageCut 0.13.0 build with [the opt-in window resize change](https://github.com/dcc-mcp/stagecut/pull/77). The recorder retained the same Windows Graphics Capture item. It filled the margins with a solid color when the window shrank. No desktop capture or additional window was used. The edit removed idle time, shortened the resize and download waits, and added camera moves. All four instructions and the verification message were visible in Chrome during capture.

The downloaded `DCC.Buddy_0.1.18_x64-setup.exe` was 134,864,959 bytes. Its SHA-256 was `78865635d9cdce0aef280b782c25bfe760b5007bbf0d14b412128e2c882183c5`. The MP4 is hosted as a GitHub attachment. The repository includes a preview and the example code. It contains no installer or browser profile.
