import { readFileSync, statSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { basename } from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { mount, place } from './overlay.mjs';

const guide = JSON.parse(readFileSync(new URL('guide.json', import.meta.url), 'utf8'));
const titles = ['打开官方仓库', '进入发布页', '选择最新稳定版', '下载 Windows 安装包'];
const cli = process.env.GUIDEKIT_BIN ?? fileURLToPath(new URL(
  '../../target/debug/guidekit' + (process.platform === 'win32' ? '.exe' : ''), import.meta.url));

function sdk(command, request) {
  return JSON.parse(execFileSync(cli, [command], {input:JSON.stringify(request),encoding:'utf8'}));
}

// Select only the live public link for the current page. No fallback coordinates.
function find(index) {
  const repo = '/dcc-mcp/dcc-mcp-desktop';
  const path = location.pathname;
  if (location.origin !== 'https://github.com') return;
  const links = Array.from(document.links).filter(a => a.origin === location.origin &&
    a.getClientRects().length && getComputedStyle(a).visibility === 'visible');
  const latest = container => container && links.some(a => container.contains(a) &&
    a.pathname === repo+'/releases/latest' && a.textContent.trim() === 'Latest');
  if (index === 1 && path === '/search')
    return links.find(a => a.pathname === repo && a.textContent.trim() === repo.slice(1));
  if (index === 2 && path === repo)
    return links.find(a => a.pathname === repo+'/releases' && a.textContent.trim() === 'Releases');
  if (index === 3 && path === repo+'/releases') {
    return links.find(a => /^DCC Buddy v\d+\.\d+\.\d+$/.test(a.textContent.trim()) &&
      a.pathname === repo+'/releases/tag/'+a.textContent.trim().split(' ').pop() &&
      latest(a.closest('section')));
  }
  if (index === 4 && path.startsWith(repo+'/releases/tag/')) {
    const tag = path.split('/').pop();
    const title = Array.from(document.querySelectorAll('main h1'))
      .find(h => h.textContent.trim() === 'DCC Buddy '+tag);
    // null is a rejected release. Only undefined can mean lazy asset loading.
    if (!/^v\d+\.\d+\.\d+$/.test(tag) || !latest(title?.parentElement)) return null;
    const file = 'DCC.Buddy_' + tag.slice(1) + '_x64-setup.exe';
    return links.find(a => a.pathname === repo+'/releases/download/'+tag+'/'+file);
  }
}

async function measure(index, locate, demoMotion) {
  if (document.hidden) throw Error('Chrome tab is hidden');
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches && !demoMotion;
  const center = async element => {
    const rect = element.getBoundingClientRect();
    const start = scrollY;
    const end = Math.min(document.scrollingElement.scrollHeight - innerHeight,
      Math.max(0, start + rect.top + (rect.height - innerHeight)/2));
    if (reduce || Math.abs(end-start) < 20) {
      element.scrollIntoView({behavior:'instant', block:'center', inline:'nearest'});
      return;
    }
    const time = performance.now(), duration = Math.min(1050, 390 + Math.abs(end-start)*.38);
    await new Promise((resolve, reject) => {
      let raf;
      const timer = setTimeout(() => finish(Error('Scroll timed out')), duration + 1000);
      function finish(error) {
        clearTimeout(timer);
        cancelAnimationFrame(raf);
        document.removeEventListener('visibilitychange', onVisibility);
        if (error) reject(error);
        else resolve();
      }
      function onVisibility() {
        if (document.hidden) finish(Error('Chrome tab was hidden during scroll'));
      }
      function move(now) {
        if (!element.isConnected || document.hidden) return finish(Error('Scroll target lost'));
        const t = Math.min(1, Math.max(0,(now - time)/duration));
        scrollTo({top:start+(end-start)*(t*t*(3-2*t)), behavior:'instant'});
        if (t < 1) raf = requestAnimationFrame(move);
        else finish();
      }
      document.addEventListener('visibilitychange', onVisibility);
      raf = requestAnimationFrame(move);
    });
  };
  let a = locate(index);
  if (a === null) return {error:'Release is not marked Latest'};
  if (!a && index === 4) {
    // GitHub requests expanded_assets only when the list enters the viewport.
    const assets = Array.from(document.querySelectorAll('details > summary'))
      .find(node => node.textContent.trim().startsWith('Assets') && node.parentElement.open);
    if (assets) {
      await center(assets);
      for (let n = 0; n < 32 && a === undefined; ++n) {
        await new Promise(resolve => setTimeout(resolve, 150));
        if (document.hidden) throw Error('Chrome tab is hidden');
        a = locate(index);
      }
      if (a) await new Promise(resolve => setTimeout(resolve, 300));
    }
  }
  if (!a) return {error:'No matching link',path:location.pathname};
  const initial = a.getBoundingClientRect();
  if (initial.top < 66 || initial.bottom > innerHeight-54 || index === 4) {
    await center(a);
    await new Promise(resolve => setTimeout(resolve, 160));
  }
  if (document.hidden || !a.isConnected || locate(index) !== a) return {error:'Link changed while scrolling'};
  const {x, y, width, height} = a.getBoundingClientRect();
  const hit = document.elementFromPoint(x+width/2, y+height/2);
  return {href:a.href, link:a.innerText, page:location.href, target:{x, y, width, height},
    latestTag:index === 3 ? a.pathname.split('/').pop() :
      index === 4 ? location.pathname.split('/').pop() : null,
    view:{width:document.documentElement.clientWidth,height:innerHeight}, dpr:devicePixelRatio,
    focused:document.hasFocus(), visible:document.visibilityState === 'visible', reachable:a.contains(hit)};
}

export function measureExpression(index, demoMotion = false) {
  return '(' + measure + ')(' + Number(index) + ',' + find + ',' + (demoMotion === true) + ')';
}

export const readExpression = "document.getElementById('guidekit-chrome-onboarding')?.readGuide() ?? null";

function verifiedDownload(path, asset, link) {
  if (!asset || asset.url !== link || typeof path !== 'string' || basename(path) !== asset.name ||
      asset.name !== new URL(link).pathname.split('/').pop() ||
      !/^sha256:[a-f0-9]{64}$/.test(asset.digest) || !Number.isSafeInteger(asset.size) ||
      asset.size <= 0 || statSync(path).size !== asset.size)
    throw Error('Not the expected release asset');
  const digest = createHash('sha256').update(readFileSync(path)).digest('hex');
  if ('sha256:' + digest !== asset.digest) throw Error('Installer digest mismatch');
  return true;
}

export function presentation(data, generation, download, demoMotion = false) {
  const {view, target, dpr, page, href, reachable, visible} = data;
  const url = new URL(page);
  const repo = '/dcc-mcp/dcc-mcp-desktop';
  const path = url.pathname;
  const link = new URL(href);
  if (url.origin !== 'https://github.com' || link.origin !== url.origin ||
      link.search || link.hash || link.username || link.password ||
      visible !== true || reachable !== true || !Number.isSafeInteger(generation) || generation <= 0 ||
      ![target?.width,target?.height,target?.x,target?.y,view?.width,view?.height,dpr].every(Number.isFinite) ||
      dpr <= 0 || view.width <= 0 || view.height <= 0 ||
      target.width <= 0 || target.height <= 0 || target.x < 0 || target.y < 0 ||
      target.x + target.width > view.width || target.y + target.height > view.height)
    throw Error('No verified in-view target');
  const tag = path.split('/').pop();
  const release = path === repo+'/releases/tag/'+tag && /^v\d+\.\d+\.\d+$/.test(tag)
    && data.latestTag === tag;
  const releases = release || path === repo+'/releases';
  const installation = repo+'/releases/download/'+tag+'/DCC.Buddy_'+tag.slice(1)+'_x64-setup.exe';
  const stable = /^\/dcc-mcp\/dcc-mcp-desktop\/releases\/tag\/v\d+\.\d+\.\d+$/;
  if (!(path === '/search' && link.pathname === repo ||
        path === repo && link.pathname === repo+'/releases' ||
        path === repo+'/releases' && stable.test(link.pathname) && data.latestTag === link.pathname.split('/').pop() ||
        release && link.pathname === installation))
    throw Error('Unexpected repository, release or installer');
  const facts = {
    'repository.open': releases || path === repo,
    'releases.open': releases,
    'release.open': release,
  };
  const step = sdk('evaluate', {guide, facts});
  const index = guide.steps.findIndex(s => s.id === step.step_id) + 1;
  if (!index || !titles[index-1]) throw Error('Unexpected guide state');
  let heading = titles[index-1], body = step.instruction;
  if (download) {
    if (step.step_id !== 'windows') throw Error('No installer target');
    facts['installer.verified'] = verifiedDownload(download.path, download.asset, href);
    if (sdk('evaluate', {guide, facts}).status !== 'completed') throw Error('Guide not complete');
    heading = '安装包已下载';
    body = 'SHA-256 校验通过。双击下载的 .exe 文件，按提示完成安装。';
  }
  const anchor = {target_id:'link'};
  // Preserve the adjacent "Latest" badge when highlighting the release title.
  const card = {width:Math.min(303,view.width-40), height:138};
  const direction = place(target, view, card, step.step_id === 'latest');
  if (!direction) throw Error('Viewport too small for a note');
  const placement = direction.side;
  const request = {
    protocol:'guidekit.agent-mark.v1', operation:'show', guide_id:guide.id, step_id:step.step_id,
    surface:{id:'chrome.tab',clip:{x:0,y:0,...view},scale:1,device_pixel_ratio:dpr,theme:'light'},
    targets:{link:target,card:{x:direction.x,y:direction.y,...card}},
    generation, current_generation:generation-1,
    marks:[
      {kind:'note', id:'instruction', anchor, placement, heading, body},
      {kind:'circle', id:'focus', anchor, padding:8},
      {kind:'underline', id:'ink', anchor, offset_y:2},
      {kind:'arrow', id:'pointer', from:{target_id:'card'}, to:anchor}
    ]
  };
  const frame = sdk('mark',request);
  if (frame.status !== 'rendered' || frame.hidden_anchors.length || frame.items.length !== 4)
    throw Error('Incomplete GuideKit frame');
  const args = [JSON.stringify(frame), JSON.stringify(href), index, guide.steps.length, find, place, demoMotion === true];
  return {frame, expression:'(' + mount + ')(' + args.join(',') + ')'};
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [mode, arg] = process.argv.slice(2);
  const demoMotion = process.argv.includes('--demo-motion');
  if (mode === 'measure') process.stdout.write(measureExpression(+arg, demoMotion));
  else if (mode === 'read') process.stdout.write(readExpression);
  else if (mode === 'show') {
    const {download, ...measurement} = JSON.parse(readFileSync(0, 'utf8'));
    const scene = presentation(measurement, +arg, download, demoMotion);
    process.stdout.write(JSON.stringify(scene));
  } else throw Error('Expected measure <step>, show <generation> or read');
}
