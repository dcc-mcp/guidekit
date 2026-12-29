// Adapter for two already authorized DCC-CUA tasks on one MCP connection.
// The caller owns navigation, click permission, recording and stop_task.
import {measureExpression, presentation, readExpression} from './guide.mjs';

export function chromeGuide(call, browser, native, {demoMotion = false} = {}) {
  const {process_id: pid, window_handle: hwnd} = browser.target;
  const same = t => t?.process_id === pid && t?.window_handle === hwnd;
  if (!pid || !hwnd || !same(native.target) || !browser.task_id || !native.task_id ||
      browser.provider !== 'dcc-cua' || native.provider !== browser.provider)
    throw Error('Bind both DCC-CUA tasks to the same Chrome window');

  let generation = 0;
  async function send(task, method, params) {
    const reply = await call({task_id:task.task_id, method, params});
    const value = reply.structuredContent;
    if (!same(value?.task_context?.target)) throw Error('Window identity changed');
    if (reply.isError || value.result?.isError) {
      const err = Error(value.message ?? value.error ?? 'DCC-CUA refused the call');
      const d = value.details;
      err.refresh = value.code === 'session_refresh_required' && d?.phase === 'pre_dispatch' &&
        d.input_sent === 'not_sent' && d.action_attempted === false;
      throw err;
    }
    return value;
  }

  async function ready() {
    const {state} = await send(native, 'get_window_state', {});
    if (!same(state) || !state.visible || state.minimized || !state.foreground ||
        state.occlusion !== 'clear') throw Error('Window is not ready for the take');
    return state;
  }

  async function resize(frame) {
    const before = await ready();
    const {x,y,width,height} = frame;
    await send(native, 'set_window_frame', {window_state_id:before.window_state_id, frame});
    const {bounds} = await ready();
    if (![x,y,width,height].every((v,i) => v === bounds[i])) throw Error('Unconfirmed resize');
    return bounds;
  }

  async function snapshot(request, page) {
    const result = await send(browser, 'browser_snapshot', {request});
    const s = result.result.structuredContent;
    if (s.binding_quality !== 'exact' || s.endpoint_access_class !== 'driver_owned' ||
        s.tabs.length !== 1 || !s.tabs[0].active || s.tabs[0].url !== page ||
        new URL(page).origin !== 'https://github.com') throw Error('Unexpected Chrome document');
    return s;
  }

  // Obtain new opaque IDs only by checking the same task, HWND and sole active
  // document. Never reuse a snapshot after a mutation or retry an unknown click.
  async function evaluate(page, expression) {
    for (let attempt = 0; attempt < 2; attempt++) {
      const bound = await snapshot({},page);
      const pair = {target_id:bound.target_id,tab_id:bound.tabs[0].tab_id};
      const s = await snapshot(pair,page);
      if (!s.snapshot_id || s.snapshot.url !== page || s.target_id !== pair.target_id ||
          s.tabs[0].tab_id !== pair.tab_id || s.snapshot.visibilityState !== 'visible')
        throw Error('Tab changed between binding and observation');
      const request = {...pair, snapshot_id:s.snapshot_id, method:'Runtime.evaluate',
        params:{expression, awaitPromise:true, returnByValue:true}};
      try {
        const reply = await send(browser, 'browser_cdp', {request});
        const remote = reply.result.structuredContent.result;
        if (remote.exceptionDetails) throw Error('Chrome could not present the guide');
        return remote.result.value;
      } catch (err) {
        if (attempt || !err.refresh) throw err;
      }
    }
  }

  async function show(page, index, download) {
    await ready();
    const data = await evaluate(page,measureExpression(index,demoMotion));
    if (data?.page !== page || !data.focused) throw Error('No focused link on the expected page');
    const scene = presentation(data,++generation,download,demoMotion);
    const receipt = await evaluate(page,scene.expression);
    if (!receipt?.visible || receipt.step !== index || receipt.href !== data.href ||
        receipt.generation !== generation) throw Error('Guide did not attach');
    return receipt;
  }

  async function read(page, before) {
    const state = await ready();
    const sample = await evaluate(page,readExpression);
    if (!sample?.visible || sample.generation !== before.generation ||
        sample.href !== before.href || !(sample.ticks > before.ticks))
      throw Error('No fresh presentation of the bound link');
    return {bounds:state.bounds, sample};
  }

  return {hwnd, ready, show, read, resize};
}
