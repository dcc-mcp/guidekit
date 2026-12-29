// This module runs in the bound page. It never clicks links or draws page content.
export function place(target, view, card, vertical = false) {
  const gap = 86, edge = 18;
  const { x, y, width: w, height: h } = target;
  const { width: cw, height: ch } = card;
  const maxX = view.width - cw - edge, maxY = view.height - ch - edge;
  if (maxX < edge || maxY < edge) return null;
  const cx = x + w / 2, cy = y + h / 2;
  const clamp = (v, max) => Math.max(edge, Math.min(v, max));
  const top = clamp(cy - ch * 0.35, maxY);
  const left = clamp(cx - cw / 2, maxX);
  if (!vertical && view.width >= 810 && x + w + gap <= maxX) {
    return { side: 'right', x: x + w + gap, y: top };
  }
  if (!vertical && view.width >= 810 && x - gap - cw >= edge) {
    return { side: 'left', x: x - gap - cw, y: top };
  }
  const below = maxY - y - h, above = y - edge - ch;
  if (Math.max(above, below) < 38) return null;
  return below >= 60 || below >= above
    ? { side: 'bottom', x: left, y: y + h + Math.min(68, below) }
    : { side: 'top', x: left, y: y - ch - Math.min(68, above) };
}

export function mount(frame, href, index, count, find, layout, demoMotion) {
  const slot = 'guidekit-chrome-onboarding';
  const note = frame.items.find(i => i.kind === 'note');
  const outline = frame.items.find(i => i.kind === 'circle');
  const arrow = frame.items.find(i => i.kind === 'arrow');
  const ink = frame.items.find(i => i.kind === 'underline');
  if (frame.status !== 'rendered' || !frame.input_passthrough || !note || !outline || !arrow || !ink)
    throw Error('GuideKit did not produce the expected marks');
  const target = find(index);
  if (!target || target.href !== href) throw Error('Target changed before presentation');
  const previous = document.getElementById(slot);
  if (previous && typeof previous.disposeGuide !== 'function') throw Error('Overlay ID already in use');
  if (previous?.readGuide()?.generation >= frame.generation)
    throw Error('GuideKit already installed this or a newer frame');
  previous?.disposeGuide();
  const host = document.createElement('div');
  host.id = slot;
  host.setAttribute('aria-hidden', 'true');
  host.inert = true;
  host.style.cssText = 'all:initial!important;position:fixed!important;inset:0!important;z-index:2147483647!important;pointer-events:none!important;overflow:hidden!important';
  const shadow = host.attachShadow({mode:'closed'});
  // All markup is constant. Both the SDK content and the page URL are data.
  shadow.innerHTML = '<style>' +
    '*{box-sizing:border-box;pointer-events:none}' +
    'svg{position:absolute;inset:0;width:100%;height:100%;overflow:hidden}' +
    'article{position:absolute;width:min(303px,calc(100% - 40px));padding:16px 20px 18px;color:#fff;' +
      'border:1px solid #ffffff26;background:var(--ink);border-radius:16px;' +
      'box-shadow:0 14px 34px #07183638,0 2px 5px #0718361c;font:14px/1.6 var(--font)}' +
    'header{display:flex;gap:10px;align-items:center;justify-content:space-between;color:#86e4fa;' +
      'font:bold 13px/17px var(--font);letter-spacing:.02em}' +
    'div{display:flex;gap:4px}i{display:block;width:16px;height:4px;border-radius:3px;background:#ffffff38}' +
    'i.on{background:#66d9f4}h2{font:bold 20px/1.38 var(--font);margin:7px 0 4px;color:white}' +
    'p{font:15px/1.55 var(--font);margin:0;color:#edf4ff;overflow-wrap:anywhere;text-wrap:pretty}' +
    '</style><svg fill="none" stroke-linecap="round" stroke-linejoin="round">' +
    '<path id="shade" fill="#102544" fill-opacity=".17" fill-rule="evenodd"/>' +
    '<rect id="focus" fill="none" rx="11" stroke="#215ac4"/>' +
    '<path id="pen" stroke="#ffcb46"/><path id="rim" stroke="#fff" stroke-width="7"/>' +
    '<path id="arrow" stroke="#215ac4"/></svg>' +
    '<article><header><span></span><div></div></header><h2></h2><p></p></article>';
  const get = s => shadow.querySelector(s);
  const box = get('article'), focus = get('#focus'), pen = get('#pen'), line = get('#arrow');
  box.style.setProperty('--ink', frame.tokens.note_fg);
  box.style.setProperty('--font', note.body_font);
  get('span').textContent = 'Step ' + index + ' / ' + count;
  get('h2').textContent = note.heading;
  get('p').textContent = note.body;
  for (let n = 1; n <= count; n++) {
    const bar = document.createElement('i');
    if (n <= index) bar.className = 'on';
    get('div').append(bar);
  }
  focus.setAttribute('stroke-width', outline.stroke_width + 0.5);
  pen.setAttribute('stroke-width', ink.stroke_width * 2.3);
  line.setAttribute('stroke-width', arrow.stroke_width * 1.6);
  document.documentElement.append(host);
  const reduce = matchMedia('(prefers-reduced-motion: reduce)').matches && !demoMotion;
  const lifetime = new AbortController();
  const start = performance.now();
  let mounted = false, lastKey, sample, ticks = 0, raf;
  function dispose() {
    lifetime.abort();
    cancelAnimationFrame(raf);
    host.remove();
  }
  host.disposeGuide = dispose;
  function draw(el, delay, duration) {
    const length = el.getTotalLength();
    el.animate([{strokeDasharray:length,strokeDashoffset:length},
      {strokeDasharray:length,strokeDashoffset:0}], {duration, delay, easing:'ease-out',fill:'backwards'});
  }
  function paint() {
    if (!target.isConnected || target.href !== href || !host.isConnected) return dispose();
    raf = requestAnimationFrame(paint);
    ticks++;
    const view = {width:document.documentElement.clientWidth, height:innerHeight};
    let rect = target.getBoundingClientRect();
    if (index === 4 && sample && view.width !== sample.view.width &&
        Math.abs(rect.y + rect.height/2 - view.height/2) > 3) {
      target.scrollIntoView({block:'center',behavior:'instant'});
      rect = target.getBoundingClientRect();
    }
    const {x, y, width:w, height:h} = rect;
    const card = {width:box.offsetWidth, height:box.offsetHeight};
    const key = [x,y,w,h,view.width,view.height,card.width,card.height].join('/');
    if (lastKey === key) return;
    lastKey = key;
    const pos = layout(rect, view, card, note.placement === 'top' || note.placement === 'bottom');
    if (!w || !h || !pos || x < 0 || y < 0 || rect.right > view.width || rect.bottom > view.height) {
      host.style.setProperty('visibility','hidden','important');
      sample = null;
      return;
    }
    host.style.setProperty('visibility','visible','important');
    const {side, x:bx, y:by} = pos;
    box.style.left = bx + 'px';
    box.style.top = by + 'px';
    // The SDK padding and pen offsets are in CSS pixels. Only re-anchor on reflow.
    const pad = ink.from.x - outline.bounds.x;
    const bottom = rect.bottom + ink.from.y - (outline.bounds.y + outline.bounds.height - pad);
    const cut = ['M',x-pad+11,y-pad, 'h',w+2*pad-22, 'q11 0 11 11', 'v',h+2*pad-22,
      'q0 11 -11 11','h',22-w-2*pad,'q-11 0 -11 -11','v',22-h-2*pad,'q0 -11 11 -11z'];
    get('#shade').setAttribute('d', ['M0 0H',innerWidth,'V',view.height,'H0Z',...cut].join(' '));
    for (const [key,val] of Object.entries({x:x-pad, y:y-pad, width:w+pad*2, height:h+pad*2})) {
      focus.setAttribute(key, val);
    }
    pen.setAttribute('d','M '+x+' '+bottom+' q '+w*.45+' -2.8 '+w+' -1');
    const cx = x + w/2, cy = y + h/2;
    const horizontal = side === 'left' || side === 'right';
    const startX = horizontal ? (side === 'right' ? bx-7 : bx+card.width+7) : bx+card.width*.62;
    const startY = horizontal ? by+card.height*.57 : (side === 'top' ? by+card.height+6 : by-6);
    const endX = horizontal ? (side === 'right' ? rect.right+pad+6 : x-pad-6) : cx;
    const endY = horizontal ? cy : (side === 'top' ? y-pad-5 : rect.bottom+pad+5);
    const controlX = (startX+endX)*.5 + (horizontal ? 0 : 17);
    const controlY = (startY+endY)*.5 + (horizontal ? 15 : 0);
    const angle = Math.atan2(endY-controlY, endX-controlX);
    const wing = a => [endX-12*Math.cos(a), endY-12*Math.sin(a)].join(' ');
    const path = ['M', startX,startY,'Q',controlX,controlY,endX,endY,
      'M',wing(angle-.55),'L',endX,endY,wing(angle+.55)].join(' ');
    line.setAttribute('d',path);
    get('#rim').setAttribute('d',path);
    if (!mounted && !reduce) {
      get('#shade').animate([{opacity:0},{opacity:1}],{duration:240});
      box.animate([{opacity:0,transform:'translateY(7px)'},{opacity:1,transform:'none'}],
        {duration:260,easing:'ease-out'});
      draw(focus, 80, 540);
      draw(pen, 540, 300);
      draw(get('#rim'), 140, 460);
      draw(line, 140, 460);
    } else if (!reduce && sample && sample.card.side !== side) {
      box.animate([{opacity:.55,transform:'scale(.96)'},{opacity:1,transform:'none'}],
        {duration:180,easing:'ease-out'});
      draw(get('#rim'), 0, 210);
      draw(line, 0, 210);
    }
    mounted = true;
    sample = {step:index, href, view, card:{...card,...pos},
      target:{x,y,width:w,height:h}, tip:{x:endX,y:endY}, text:box.innerText};
  }
  host.readGuide = () => ({ ...sample, generation:frame.generation, ticks, elapsed:performance.now()-start,
    dpr:devicePixelRatio, visible:document.visibilityState === 'visible' && !!sample });
  // Only acknowledge an actual press on the measured link. Never synthesize input.
  target.addEventListener('pointerdown', event => {
    if (reduce || !event.isTrusted) return;
    const ring = document.createElement('div');
    ring.style.cssText = 'position:absolute;width:30px;height:30px;border:3px solid #215ac4;' +
      'border-radius:50%;background:#16b9e630;left:'+(event.clientX-15)+'px;top:'+(event.clientY-15)+'px';
    shadow.append(ring);
    ring.animate([{transform:'scale(.28)',opacity:1},{transform:'scale(2)',opacity:0}],
      {duration:460, easing:'ease-out'}).onfinish = () => ring.remove();
  }, {signal:lifetime.signal});
  window.addEventListener('pagehide',dispose,{signal:lifetime.signal});
  window.addEventListener('resize', () => {
    const rect = target.getBoundingClientRect();
    if (rect.top < 40 || rect.bottom > innerHeight-40)
      target.scrollIntoView({block:'center',behavior:'instant'});
  }, {signal:lifetime.signal});
  paint();
  return host.readGuide();
}
