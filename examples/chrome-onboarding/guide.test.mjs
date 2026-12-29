import assert from 'node:assert/strict';
import {test} from 'node:test';
import {measureExpression, presentation} from './guide.mjs';
import {runInNewContext} from 'node:vm';
import {mount, place} from './overlay.mjs';
import {chromeGuide} from './session.mjs';
import {createHash} from 'node:crypto';
import {mkdtempSync, writeFileSync, unlinkSync, rmdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {basename, join} from 'node:path';

const repo = 'https://github.com/dcc-mcp/dcc-mcp-desktop';
const urls = ['https://github.com/search?q=dcc-mcp-desktop', repo, repo+'/releases',
  repo+'/releases/tag/v1.2.3', repo+'/releases/download/v1.2.3/DCC.Buddy_1.2.3_x64-setup.exe'];
const target = {x:90, y:249.75, width:205, height:17.5};
const view = {width:1057, height:517};
const card = {width:303, height:138};
const data = {view, target, visible:true, reachable:true, focused:true, dpr:2,
  page:urls[3], href:urls[4], latestTag:'v1.2.3'};

test('each observed destination advances the Rust evaluator and uses CSS pixels once', () => {
  for (const [i,id] of ['repository','releases','latest','windows'].entries()) {
    const {frame, expression} = presentation({...data, page:urls[i], href:urls[i+1]}, i+1);
    assert.equal(frame.step_id, id);
    assert.equal(frame.device_pixel_ratio, 2);
    assert.equal(frame.input_passthrough, true);
    assert.deepEqual(frame.items.map(i => i.kind), ['note','circle','underline','arrow']);
    assert.equal(frame.items[1].bounds.x, target.x-8);
    assert.equal(frame.items[3].to.x, target.x+target.width/2);
    assert.doesNotThrow(() => new Function('return ' + expression));
  }
});

test('same link gets a different placement after resize without overlap or clipping', () => {
  for (const [width, x, side] of [[1057,90,'right'], [705,74,'bottom'], [1057,753,'left']]) {
    const t = {...target, x};
    const p = place(t, {...view, width}, card);
    assert.equal(p.side, side);
    assert.ok(p.x >= 0 && p.y >= 0 && p.x+card.width <= width && p.y+card.height <= view.height);
    assert.ok(p.x > x+t.width || p.x+card.width < x || p.y > t.y+t.height || p.y+card.height < t.y);
  }
  assert.equal(place(target, {width:280,height:120}, card), null);
});

test('missing and off-page targets never produce a fallback frame', () => {
  for (const change of [{reachable:false},{visible:false},{target:{...target,x:-1}},
    {target:{...target,y:516}},{href:'https://example.org/'}])
    assert.throws(() => presentation({...data,...change}, 2), /No verified/);
  assert.throws(() => presentation(data, 0), /No verified/);
});

test('a stable tag alone never proves this is the latest release', async () => {
  for (const latestTag of [undefined, 'v1.2.4']) {
    assert.throws(() => presentation({...data,latestTag}, 1), /Unexpected/);
    assert.throws(() => presentation({...data,latestTag,page:urls[2],href:urls[3]}, 1), /Unexpected/);
  }
  const result = await runInNewContext(measureExpression(4), {
    location:new URL(data.page), matchMedia:() => ({matches:true}),
    document:{links:[],querySelectorAll:() => [{textContent:'DCC Buddy v1.2.3',parentElement:{}}]}
  });
  assert.equal(result.error,'Release is not marked Latest');
});

test('a suspended animation rejects without measuring a partially scrolled link', async () => {
  for (const hidden of [false,true]) {
    const link = Object.assign(new URL(repo), {
      getClientRects:() => [target], textContent:'dcc-mcp/dcc-mcp-desktop',
      getBoundingClientRect:() => ({...target,top:990,bottom:1008}),isConnected:true
    });
    let timer, listener, cancelled;
    const document = {
      links:[link],hidden:false,scrollingElement:{scrollHeight:2000},
      addEventListener:(_,fn) => {listener=fn;},
      removeEventListener:() => {listener=null;},
      elementFromPoint:() => assert.fail('no hit testing after an interrupted scroll')
    };
    const pending = runInNewContext(measureExpression(1), {
      location: new URL(urls[0]),document,scrollY:0,innerHeight:500,
      getComputedStyle:() => ({visibility:'visible'}),matchMedia:() => ({matches:false}),
      performance:{now:() => 10}, requestAnimationFrame:() => 42,
      cancelAnimationFrame:id => {cancelled=id;},
      setTimeout:fn => {timer=fn;return 1;},clearTimeout:() => {timer=null;}
    });
    if (hidden) {
      document.hidden = true;
      listener();
    } else timer();
    await assert.rejects(pending,hidden ? /hidden during scroll/ : /timed out/);
    assert.equal(cancelled,42);
    assert.equal(timer,null);
    assert.equal(listener,null);
  }
});

test('an offscreen target retains its installed generation and rejects late frames', () => {
  const {frame} = presentation(data, 7);
  const targetLink = {href:data.href, isConnected:true, addEventListener(){},
    getBoundingClientRect:() => ({...target,y:-100,right:295,bottom:-82.5})};
  const element = {style:{setProperty(){}},setAttribute(){},append(){}};
  let installed;
  const context = {
    frame,place,AbortController,matchMedia:()=>({matches:true}),devicePixelRatio:2,
    performance:{now:()=>0},requestAnimationFrame:()=>1,innerHeight:517,
    find:()=>targetLink,window:{addEventListener(){}},
    document:{
      visibilityState:'visible',
      documentElement:{clientWidth:1057,append(node){installed=node;}},
      getElementById:()=>installed,
      createElement:()=>({...element,isConnected:true,
        attachShadow:()=>({querySelector:()=>({...element,offsetWidth:303,offsetHeight:138})})})
    }
  };
  const install = '('+mount+')(frame,find().href,4,4,find,place,false)';
  const receipt = runInNewContext(install, context);
  assert.equal(receipt.visible,false);
  assert.equal(receipt.generation,7);
  context.frame = {...frame,generation:6};
  assert.throws(() => runInNewContext(install,context), /newer frame/);
  assert.equal(installed.readGuide().generation,7);
});

test('completion requires an exact release asset and independent file evidence', () => {
  assert.throws(() => presentation(data, 3, {path:'installer.exe',asset:{url:data.href}}),
    /expected release asset/);
});

test('only a matching file can complete the guide', t => {
  const dir = mkdtempSync(join(tmpdir(),'guidekit-test-'));
  const path = join(dir,basename(data.href));
  const bytes = Buffer.from('non-executable fixture');
  writeFileSync(path,bytes);
  t.after(() => { unlinkSync(path); rmdirSync(dir); });
  const asset = {name:basename(path),url:data.href,size:bytes.length,
    digest:'sha256:'+createHash('sha256').update(bytes).digest('hex')};
  assert.match(presentation(data,2,{path,asset}).frame.items[0].body,/SHA-256/);
  writeFileSync(path,Buffer.alloc(bytes.length));
  assert.throws(() => presentation(data,3,{path,asset}),/digest mismatch/);
  assert.throws(() => presentation({...data,href:data.href+'.sig'},4),/Unexpected/);
  assert.throws(() => presentation({...data,href:data.href.replace('1.2.3','1.2.4')},5),/Unexpected/);
});

const targetWindow = {process_id:8,window_handle:11};
const browser = {provider:'dcc-cua',task_id:'browser',target:targetWindow};
const native = {...browser,task_id:'window'};
const state = {...targetWindow,visible:true,foreground:true,minimized:false,occlusion:'clear',
  bounds:[10,20,1500,1100],window_state_id:'fresh'};
const reply = fields => ({structuredContent:{task_context:{target:targetWindow},...fields}});

test('resize needs the same foreground native window and confirmed bounds', async () => {
  const frame = {x:10,y:20,width:1500,height:1100};
  const calls = [];
  const agent = chromeGuide(async request => {
    calls.push(request);
    return reply({state});
  }, browser, native);
  assert.deepEqual(await agent.resize(frame),state.bounds);
  assert.deepEqual(calls.map(r => r.method),['get_window_state','set_window_frame','get_window_state']);
  assert.deepEqual(calls[1].params,{window_state_id:'fresh',frame});
  await assert.rejects(agent.resize({...frame,width:1280}), /Unconfirmed/);
  assert.throws(() => chromeGuide(null,browser,{...native,target:{...targetWindow,process_id:9}}),/same Chrome/);
  const blocked = chromeGuide(async () => reply({state:{...state,foreground:false}}), browser, native);
  await assert.rejects(blocked.resize(frame), /not ready/);
});

test('refresh only on a known pre-dispatch refusal and never accept a stale renderer', async () => {
  let epoch=0, evaluations=0, tick=17, refusal='not_sent';
  const agent=chromeGuide(async ({method,params:{request:r}}) => {
    if (method === 'get_window_state') return reply({state});
    if (method === 'browser_snapshot') {
      if (!r.tab_id) epoch++;
      return reply({result:{structuredContent:{binding_quality:'exact',endpoint_access_class:'driver_owned',
        target_id:'window'+epoch,tabs:[{active:true,tab_id:'tab'+epoch,url:data.page}],
        snapshot:{url:data.page,visibilityState:'visible'},snapshot_id:'snapshot'+epoch}}});
    }
    assert.equal(r.snapshot_id,'snapshot'+epoch);
    assert.equal(r.tab_id,'tab'+epoch);
    evaluations++;
    if (evaluations === 1 || refusal === 'unknown')
      return {...reply({code:'session_refresh_required',details:{
        phase:'pre_dispatch',input_sent:refusal,action_attempted:false}}),isError:true};
    const value = {visible:true,href:data.href,generation:3,ticks:tick};
    return reply({result:{structuredContent:{result:{result:{value}}}}});
  },browser,native);
  const before={href:data.href,generation:3,ticks:16};
  assert.equal((await agent.read(data.page,before)).sample.ticks,17);
  assert.equal(evaluations,2);
  tick=16;
  await assert.rejects(agent.read(data.page,before),/No fresh/);
  refusal='unknown';
  await assert.rejects(agent.read(data.page,before),/refused/);
  assert.equal(evaluations,4);
});
