# GuideKit Web SDK v1

## Headless runtime package

Use the **runtime pack** to run the Rust engine with a single local dependency. No Agent, Node server, DOM or import from a demo is required. The original package entry still exposes the presentation SDK. A normal lightweight pack can use an explicit WASM byte array or an installed GuideKit executable. The opt-in tarball embeds the compiled Rust module behind a dynamic import.

From sdk/ after building the [WASM adapter](../adapters/wasm/README.md) and installing the locked SDK development dependencies:

```sh
vx node pack-runtime.mjs
vx node verify-package.mjs
```

The first command emits dcc-mcp-guidekit-runtime-0.1.0.tgz locally. The second builds a pack, installs it offline in a separate temporary package, compiles the [TypeScript consumer](consumer.ts) in strict mode and runs it. Neither publishes anything. Install that tarball in your own project using your package manager, for example `vx npm install ./dcc-mcp-guidekit-runtime-0.1.0.tgz`.

```ts
import { createRuntime, createSession, register, SurfaceAdapter } from '@dcc-mcp/guidekit/runtime'

const engine = await createRuntime()
const surfaces = register(
  new SurfaceAdapter('editor', {
    options: { kind: 'handoff', label: 'Preferences', target: 'preferences' },
    check: { kind: 'verify', label: 'Check preview', verify: verifyCurrentPreview },
  }),
  new SurfaceAdapter('preferences', {
    stamp: { kind: 'fact', label: 'Add stamp', activate: enableStamp, read: isStampEnabled },
    return: { kind: 'return', label: 'Back', target: 'editor' },
  }),
)
const dispatch = await createSession(engine, reviewedCourse, surfaces)
const current = await dispatch()
// Inside a trusted handler for an explicit user action:
const waiting = await dispatch({ action: 'use', binding: current.binding })
// After the host confirms entry into the registered destination:
const entered = await dispatch({ action: 'enter', binding: waiting.binding })
// Keep the latest binding for every action. On teardown call engine.close().
```

- A course references IDs only. The host owns navigation, UI, event authentication, approved capability handlers and any sensitive boundary. The registry resolves a declared destination but never launches a URL. A missing binding, undeclared target or unknown capability cannot advance the course.
- A verifier must read actual evidence for that request, respect AbortSignal and return `{binding, ok}`. Only strict true and the current binding pass. No built-in successful verifier exists. The optional second argument to dispatch can only veto an otherwise valid receipt. No focus listener verifies a step.
- The portable dispatcher returns snapshots with step, binding, status, facts and total. Commands are use, enter, ack, pause, resume, cancel, retry and replay. Submit ack only for a manual boundary after the user explicitly exits it. Do not resolve, observe or drive the external application during a private step. Keep host-specific strings, simulated failures and display logic outside the runtime.
- For the light package, call `createRuntime(bytes)` with the reviewed import-free module. For a native process in a trusted Node backend import `processRuntime` from `@dcc-mcp/guidekit/runtime/node` and supply an approved absolute executable path to it. Never pass a path from guide data. Browser entry points do not import Node builtins.
- The adapter retains no credential store. Persist only trusted, redacted journals with the low-level WASM handle API. Real external verification must remain with an authenticated host.


Import from the pinned repository subdirectory sdk/ (copy the directory into a vendor folder or install a local tarball). Browser ESM, no React dependency. Files index.js, index.d.ts, guidekit.css, i18n.js, core.js and dom.js ship as source. Package name @dcc-mcp/guidekit. Relative imports also work.

```ts
import { createGuideKit } from './vendor/guidekit/index.js'
import './vendor/guidekit/guidekit.css'

const kit = createGuideKit({
  product: 'dcc-buddy', user: localUserKey, version: appVersion,
  root: document.body, // optional overlay parent
  resolveAnchor: id => anchors.get(id) ?? null, // HTMLElement
  onAction: (action, detail) => { /* handle allowlisted IDs here */ },
  onChange: snapshot => { /* snapshot is Active | null */ },
  guides: [
    { id: 'welcome', trigger: 'first', priority: 10,
      steps: [{kind:'modal', title:'欢迎', body:'开始了解工作区。'}] },
    { id: 'changes', trigger: 'version', revision: '1',
      steps: [{kind:'banner',body:'新功能已就绪。'}] },
    { id: 'connect', trigger: 'manual',
      steps: [{kind:'spotlight', anchor:'connect', title:'连接', body:'选择软件',
               advanceOn:'verified', actions:[{id:'open',label:'打开设置'}]}] }
  ]
})
kit.start({ready:true}) // call after mount, evaluates launch triggers
kit.update({ready:false}) // merge facts, check condition triggers
kit.emit('verified', {connected:true}) // host-confirmed event
kit.replay('connect') // manual, respects conditions and exclusivity
kit.refresh() // re-resolve anchors after React commits
kit.dismiss() // or kit.snooze(3600000), kit.complete(), kit.next()
kit.destroy() // effect cleanup
```

All methods synchronous. Active = {id:string,index:number,step:Step,total:number}. kit.current() returns Active | null. onAction receives (id, {guideId,index,value?}); no automatic advancement for custom actions. Let Rust evaluate_json decide business completion, then emit an event. No scripts or HTML in guide content.

Guide = {id,trigger,steps,priority?:number,revision?:string,event?:string,when?:Record<string,boolean>}. trigger: first | version | upgrade | revision | event | condition | manual. First is once per product/user/guide, version per exact app version and revision, revision per content revision. One active surface per kit. No empty content. Manual replay replaces the active surface only on successful resolution.

Step = {kind,title?:string,body?:string,anchor?:string,advanceOn?:string,actions?:{id:string,label:string}[],items?:{id:string,label:string,done?:boolean}[],options?:string[],nextLabel?:string}. kind: tooltip | popover | hotspot | spotlight | modal | banner | toast | inline | checklist | sidebar | survey. First four and inline require a host-resolved anchor. Multiple steps form a tour. Use inline for an empty state and sidebar with actions for a resource center. No arbitrary selectors. All text is plain text. Default controls are Chinese.

## Trusted host content

Step adds `badge?: string` and kind `'popover'` (anchored like tooltip, with interactive focus). Both tooltip and popover include an arrow oriented toward the resolved target. Options adds the following host-only hook, never read from guide data.

```ts
mountContent?: (container: HTMLElement, active: Active, api: GuideKit) => void | (() => void)
```

The hook runs once on each mounted step, after the body and before actions, with a connected empty div.gk-content. Return a disposer for your React root or portal. It runs before replacement, dismissal and destroy. For a fully host-rendered step set a title or badge, an anchor, and `advanceOn` to hide Next. Options also accepts `hostControls?: boolean` (true hides SDK footer and close button; provide accessible close controls in the host). Use `kit.refresh()` after anchor changes. CSS variables `--gk-width` and `--gk-z` may be set on the overlay parent.

## Build, test and package

Run in sdk/ with VX. The npm.cjs helper invokes npm bundled with the selected Node 22, also on Windows with a separate older global npm. No runtime dependencies. Production consists of ESM JS, declarations and CSS. Build checks source syntax and consumer types without generating a second copy.

```sh
vx node npm.cjs ci --ignore-scripts --no-audit --no-fund
vx node npm.cjs run build
vx node npm.cjs test
vx node npm.cjs pack
```

Install the resulting dcc-mcp-guidekit-0.1.0.tgz locally in the consumer, importing @dcc-mcp/guidekit and @dcc-mcp/guidekit/guidekit.css. For vendoring, copy only the runtime files listed above and LICENSE from a reviewed commit. No registry publication required. To exercise the runnable component in this checkout, import the following in a Vite entry with an empty main element. The test suite also mounts this same example in memory.

```js
import './sdk/guidekit.css'
import { mountExample } from './sdk/example.js'
const dispose = mountExample(document.querySelector('main'))
// Call dispose() when leaving the host view.
```

In React, create the kit in an effect after the anchor refs exist. Destroy it on unmount or identity change. For an existing complex panel, use a portal and unmount via the hook. With hostControls enabled, the host owns heading and accessible controls. Supply the step title for the accessible dialog name. Always unmount React content before removing the parent.

```tsx
// In a component, use a stable callback or define this inside the kit effect.
mountContent(container, active, api) {
  if (active.id !== 'connect') return
  setPortal({ container, close: () => api.dismiss() })
  return () => setPortal(null)
}
// Render in the same React tree:
portal && createPortal(<ConnectionPanel onClose={portal.close} />, portal.container)
```

## Policy and limits

- Conditions are an AND of exact boolean facts. Missing is distinct from false. Provide a stable opaque local user key, never credentials. Automatic selection uses descending priority, then input order. No second surface interrupts an active guide. An invalidated condition removes the surface. Call update after eligibility changes, refresh after layout changes. Event delivery is bounded to the current controller session.
- Storage defaults to localStorage, with per-controller fallback on failure. Set storage to null for memory only. Entries contain shown, dismissed, completed or snoozed with a deadline. Display marks a nonmanual guide shown after a microtask to avoid a React StrictMode provisional mount. Automatic display resumes on a new scope or an expired snooze at the next matching evaluation. Event and condition triggers also use revision. No timer wakes a sleeping app. Manual replay ignores history but checks conditions and anchor availability. Exclusivity is per controller, not across windows.
- Use advanceOn for observed tasks. Next cannot skip the gate. If the next anchor is missing, refresh retries it. Use trusted complete only after host verification. Action IDs, checklist IDs and survey answer values go to onAction. No network requests or answer storage. The host owns translation, allowlists, links and any consequential effects. Never pass untrusted JSON as controller options. Provide only guides as data. Functions, HTML and CSS from declarations are not evaluated.
- Use native dialog-capable WebViews. Modal, sidebar and survey use showModal for focus containment. Tooltip is an interactive nonmodal dialog, hotspot a disclosure, spotlight a pointer-transparent mask. Escape closes focused overlays. Floating panels require a visible anchor and at least 96 px clear space above or below plus gaps. Use an untransformed overlay parent outside clipped regions. Labels can override control text. Toast defaults to eight seconds unless interactive, hovered or focused.
- To replace rendering use createController(options, view) with available, show, refresh and clear as specified in index.d.ts. It performs delivery only. Keep business facts and Rust guide evaluation in the host. The optional DOM renderer has no access to DCC APIs. Tests simulate layout rectangles and native dialog methods, so real host validation is still needed for DPI, focus trapping and physical occlusion.

## Delivery scheduling (v1)

`trigger: "upgrade"` uses explicit `Options.previousVersion?: string` supplied by the host. Require strictly newer numeric major.minor[.patch] releases. First install, same version, rollback, unknown or prerelease values do not match. Keep version for exact-version delivery. `Options.autoBudget?: number` defaults to 1 per controller for first/version/revision/upgrade/condition. Explicit host events, requested snooze reminders and manual replays are independent of this launch budget. At most eight waiting event guides are retained by priority, coalesced by guide ID. Recheck facts and history before delivery. Dismissal, completion or snooze drains queued events in a microtask.

When an anchor disappears or is not ready between steps the old surface is removed, current() returns null and onChange(null) fires. refresh() retries the waiting step, dismiss() cancels even while waiting, replay() can replace it. Storage is reread before delivery. Explicit host callbacks may call complete() synchronously.

## Localization contract

```ts
export type Params = Readonly<Record<string, string | number | boolean>>
export type Message = string | { key: string; params?: Params; defaultText?: string }
export type Translator = (key: string, params: Params, locale: string) => string | null | undefined
export type Messages = Readonly<Record<string, Readonly<Record<string, string>>>>
export interface LocaleOptions {
  locale?: string
  fallbackLocale?: string
  dir?: 'auto' | 'ltr' | 'rtl'
  translate?: Translator
  messages?: Messages
}
// Options extends LocaleOptions. GuideKit adds:
interface LocalizedKit {
setLocale(locale: string, overrides?: Omit<LocaleOptions, 'locale'>): void
t(message: Message): string
back(): boolean
readonly locale: string
readonly dir: 'ltr' | 'rtl'
}
```

Step.title, badge, body, nextLabel, action/item label, survey options and Options.labels accept Message. Active.step keeps raw messages. Use api.t(message) for trusted host content. The DOM renderer updates its own nodes in place. The host owns localization inside mountContent. Call kit.setLocale(language) from your existing language subscription, or pass a refreshed translate/messages in overrides. No remount, second exposure or onChange. Default locale zh-Hans, fallback en. System keys are guidekit.guide, close, later, next, back, done, expand, progress, step, checked and unchecked (all prefixed guidekit.). Progress and step receive {current,total}, checked/unchecked receive {label}. Plain text templates use {name}. Return null, undefined or the unchanged key for missing translations. Only plain text is rendered.

### Use an existing translation service

```ts
// appI18n is your host adapter. Use its exact-locale lookup, without automatic fallback.
const kit = createGuideKit({
  ...options,
  locale: appI18n.language,
  translate: (key, params, language) => appI18n.lookupExact(language, key, params) ?? null,
  labels: { close: { key: 'common.close', defaultText: 'Close' } }
})
kit.start()
const unsubscribe = appI18n.onLanguageChanged(language => kit.setLocale(language))
// On teardown call unsubscribe() and kit.destroy().
```

The host translator is synchronous. Resolve asynchronous catalogs first, then call setLocale with the new messages. Supply exact-locale results so an external framework's fallback does not override script selection. Use the host for ICU plural rules, number formatting and rich React content. Use the optional View.localize(active, api) for custom renderers. Survey options with message descriptors return their stable key in action detail.value. String options retain their original value.

### Plain JS and legacy text

```js
import { localizedExample } from './sdk/example.js'
const kit = localizedExample(document.querySelector('main'), 'zh-HK')
kit.setLocale('ar') // Existing nodes switch to RTL, including the logical end sidebar.
kit.setLocale('en', {messages:{en:{'course.heading':'Hello {name}', 'course.body':'Choose a tool.'}}})
// kit.destroy() on unmount
```

The earlier Quick Start uses literal strings. Literals remain unchanged even if they look like a key or contain braces. For descriptors, each locale tries the host function, then the matching flat catalog. System controls additionally use built-ins. Locale candidates use canonical BCP 47 tags, then less specific forms, then fallbackLocale (English by default). Invalid locale input uses the fallback. Chinese region tags infer the script with Intl.Locale. Explicit script wins. Traditional Chinese never implicitly uses bare zh or a Simplified Chinese fallback. Use zh-Hans and zh-Hant catalogs for shared regional strings. Missing content uses defaultText or an empty string. Include defaultText for messages that must stay visible while switching incomplete catalogs. A guide without resolvable content is not shown. Guide IDs, event names, action IDs, anchor IDs and history keys never depend on locale.

## Locale refresh and performance

Calling `kit.setLocale(kit.locale)` with no overrides is a no-op. Use `kit.setLocale(kit.locale, {})` after the current translator or dictionary changes in place. This explicitly refreshes the locale index, labels and layout. To move a target without retranslating call `kit.refresh()`. Locale plans and parsed tags each have a 64-entry cap. A WeakMap indexes catalog names by dictionary identity. User-specific translations are never cached globally. Provide a new dictionary object when adding locale keys or refresh explicitly.

Run in sdk/ after the build steps above. The first command measures the local SDK. The following commands extract a clean baseline and rotate both versions through the same workload. Use a checkout with the baseline commit available.

```powershell
vx node bench.mjs
$dir = Join-Path $env:TEMP ("guidekit-baseline-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
vx git archive --format=zip --output="$dir/base.zip" db642b823e8104b86b3dd91b222a14a0b8dee783:sdk
Expand-Archive -LiteralPath "$dir/base.zip" -DestinationPath "$dir/base"
vx node bench.mjs "$dir/base" .
```

Set REPORT to a new filename to preserve results. Existing reports are never overwritten. Local reports include SDK paths and CPU model, review before sharing. The [recorded sample](benchmark.json) removes local paths and CPU details. Its baseline and candidate hashes cover the exact runtime files read during the comparison. Git checkout line endings can change file hashes.

Median microseconds per operation, Node 22.24.0 and jsdom 26.1.0, one paired run against db642b8. Each case uses 120 warmups then 600 samples in rotating blocks of 30. The clock surrounds the synchronous operation only. Assertions check rendered content, panel identity and suppressed exposures outside the timed region.

| Case | Before | After |
| --- | ---: | ---: |
| Identical locale, popover | 685.9 | 0.1 |
| Real zh-CN / en-US / ja-JP switch, popover | 769.5 | 659.1 |
| Real switch, banner | 56.5 | 32.7 |
| Recreate and start a previously dismissed version guide | 34.4 | 8.7 |
| Update the dismissed guide | 2.6 | 2.6 |
| Replay literal banner | 253.3 | 260.4 |

The identical-locale result is near timer resolution. It skips all localization work and cannot predict actual language switching. In a separate 150-switch warm diagnostic, Intl.Locale constructions fell from 800 to zero. Both variants still performed 150 computed-style checks in jsdom. Real WebViews can use native checkVisibility. The measurements exclude browser paint, GPU work and user interaction. They do not estimate human productivity.
