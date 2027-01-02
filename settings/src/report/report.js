/* One app's timeline, from the data in this file. Adapted from site/report.js. It loads nothing and sends nothing.
   Times are the clock of the PC where the log was written, so they are read as if they were UTC. Time runs left to right, in Arabic too.
   Names of files and addresses are only ever put into the page as text. */
(() => {
  const D = JSON.parse(document.getElementById('data').textContent), W = D.words, AR = D.language === 'ar', root = document.querySelector('.timeline');
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e };
  const fill = (k, v) => W[k].replace(/\{(\w+)\}/g, (_, x) => v[x]), clamp = (v, a, b) => Math.min(b, Math.max(a, v)), two = n => ('' + n).padStart(2, '0');
  const few = n => n < 1000 ? '' + n : n < 1e4 ? (n / 1000).toFixed(1).replace('.0', '') + 'k' : Math.floor(n / 1000) + 'k';
  const many = n => n === 1 ? W.once : AR && n === 2 ? W['times-2'] : fill(AR && n % 100 >= 3 && n % 100 <= 10 ? 'times-few' : 'times', { n });
  const day = t => { const d = new Date(t * 1000); return `${d.getUTCDate()} ${W.months.split(' ')[d.getUTCMonth()]}` }, clock = (t, sec = true) => { const d = new Date(t * 1000); return `${two(d.getUTCHours())}:${two(d.getUTCMinutes())}${sec ? ':' + two(d.getUTCSeconds()) : ''}` };
  const when = t => `${day(t)} ${clock(t)}`, stretch = (a, b) => a === b ? when(a) : Math.floor(a / 86400) === Math.floor(b / 86400) ? `${when(a)} – ${clock(b)}` : `${when(a)} – ${when(b)}`;
  const time = text => { const b = el('bdi', 'soft', text); b.dir = AR ? 'auto' : 'ltr'; return b };
  const GROUPS = D.groups, FILES = new Set(GROUPS[0][1]), CLOSEST = 20, APART = 46, ROW = 30;
  const TICKS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400, 21600, 43200, 86400, 172800, 604800, 2419200];
  // [start, end, kind, name, path, change or move, times, refused]
  const events = D.events.map(([a, b, k, w, p, did, n, no]) => ({ a, b, k: D.kinds[k], w: D.names[w], p: D.names[p], did, n, no: !!no }));
  const FULL = D.full; let [from, to] = FULL, chosen = null, hover = null;

  const button = (text, name, act) => { const b = el('button', '', text); b.type = 'button'; if (name) { b.setAttribute('aria-label', name); b.title = name } b.onclick = act; return b };
  const tools = el('div', 'tools'), range = el('output', 'range'), box = el('div', 'picture'), canvas = el('canvas'), tip = el('div', 'tip'), panel = el('div', 'found'), c = canvas.getContext('2d');
  tools.append(button('−', W['zoom-out'], () => zoom(.5)), button('+', W['zoom-in'], () => zoom(2)), button(W['whole-time'], '', () => set(...FULL)), range);
  box.tabIndex = 0; box.setAttribute('role', 'application'); box.setAttribute('aria-label', W.timeline + '. ' + W['timeline-hint']); canvas.setAttribute('aria-hidden', 'true'); tip.hidden = panel.hidden = true; panel.setAttribute('aria-live', 'polite');
  box.append(canvas, tip); root.append(tools, box, panel);

  let wide, x0, x1, high, rows, heads, colour = {}, scale = 1;
  const layout = () => {
    const width = box.clientWidth; wide = width >= 640; const side = wide ? 180 : 0; x0 = AR ? 4 : side + 4; x1 = width - (AR ? side : 0) - 4; rows = []; heads = [];
    let y = 88; for (const [g, kinds] of GROUPS) { heads.push({ g, y }); y += 30; for (const k of kinds) { const name = wide ? 0 : 20; rows.push({ k, y, h: ROW + name, mid: y + name + ROW / 2 }); y += ROW + name } y += 6 }
    high = y + 14; canvas.style.height = high + 'px'; scale = Math.min(3, devicePixelRatio || 1); canvas.width = width * scale; canvas.height = high * scale;
    const s = getComputedStyle(document.documentElement); for (const k of ['bg', 'panel', 'raised', 'line', 'cline', 'text', 'soft', 'accent', 'in', 'no', 'mon', 'monfill', 'pro', 'profill']) colour[k] = s.getPropertyValue('--' + k).trim() };
  const px = t => x0 + (t - from) / (to - from) * (x1 - x0), at = x => from + (x - x0) / (x1 - x0) * (to - from);

  // events that would touch become one mark; worked out from the first one, so that moving does not change the groups
  let marks = [], forZoom = 0;
  const gather = () => { const per = (x1 - x0) / (to - from); if (Math.abs(per - forZoom) < per * 1e-6) return; forZoom = per; marks = []; const open = {}, mid = Object.fromEntries(rows.map(r => [r.k, r.mid]));
    for (const e of events) { const m = open[e.k]; if (m && (e.a - m.a) * per < APART) { m.list.push(e); m.last = Math.max(m.last, e.a); m.end = Math.max(m.end, e.b); m.no += e.no } else marks.push(open[e.k] = { a: e.a, last: e.a, end: e.b, k: e.k, y: mid[e.k], no: +e.no, list: [e] }) } };

  const font = (size = 13, weight = 400) => `${weight} ${size}px "Segoe UI",system-ui,Tahoma,sans-serif`;
  const cut = (text, room, size, weight) => { c.font = font(size, weight); if (c.measureText(text).width <= room) return text; let n = text.length; while (n > 3 && c.measureText(text.slice(0, n) + '…').width > room) n -= Math.ceil(n / 12); return n > 3 ? text.slice(0, n) + '…' : '' };
  // from the left edge x, or to the right edge
  const write = (text, x, y, color, size = 13, weight = 400, align = 'left') => { c.font = font(size, weight); c.fillStyle = color; c.textAlign = align; c.textBaseline = 'middle'; c.direction = AR ? 'rtl' : 'ltr'; c.fillText(text, x, y + .5) };
  const pill = (x, y, w, h, r) => { c.beginPath(); c.roundRect(x, y, w, h, r) };
  const hatch = (x, y, w, h) => { c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip(); c.strokeStyle = colour.line; c.lineWidth = 1; c.beginPath(); for (let i = Math.floor((x - h) / 7) * 7; i < x + w; i += 7) { c.moveTo(i, y + h); c.lineTo(i + h, y) } c.stroke(); c.restore() };
  const refused = (x, y, r) => { c.lineWidth = 2; c.strokeStyle = colour.no; c.fillStyle = colour.panel; c.beginPath(); c.arc(x, y, r, 0, 7); c.fill(); c.stroke(); c.beginPath(); c.moveTo(x - r * .55, y); c.lineTo(x + r * .55, y); c.stroke() };

  function drawMark(m) {
    const x = px(m.a), end = Math.min(x1, px(m.end)), n = m.list.length; m.box = null; if (x > x1 + 8 || Math.max(end, x + 60) < x0) return;
    if (end - x > 8) { c.fillStyle = colour.accent; c.globalAlpha = .45; c.fillRect(Math.max(x0, x), m.y + 9.5, end - Math.max(x0, x), 2); c.globalAlpha = 1 }
    if (n === 1) { if (m.no) refused(x, m.y, 6.5); else { c.fillStyle = colour.accent; c.beginPath(); c.arc(x, m.y, 6.5, 0, 7); c.fill() } m.box = [x - 8, x + 8] }
    else { const all = m.no === n, before = all ? 14 : 0, text = few(n); c.font = font(13, 600); const w = Math.max(22, c.measureText(text).width + 12) + before, left = Math.min(x - 7, Math.max(x1 - w - 7, x - w));
      pill(left, m.y - 10, w, 20, 10); c.fillStyle = all ? colour.panel : colour.accent; c.fill(); if (all) { c.strokeStyle = colour.no; c.lineWidth = 2; c.stroke() }
      write(text, left + before + (w - before) / 2, m.y, all ? colour.no : colour.in, 13, 600, 'center'); if (all) refused(left + 10, m.y, 4.5); else if (m.no) refused(left + w, m.y - 7, 4.5); m.box = [left, left + w + (m.no && !all ? 5 : 0)] }
    if (m === hover || chosen && chosen.k === m.k && chosen.a === m.a && chosen.last === m.last) { c.strokeStyle = colour.text; c.lineWidth = 2; pill(m.box[0] - 3, m.y - 13, m.box[1] - m.box[0] + 6, 26, 8); c.stroke() } }

  let flags = [];
  function draw() {
    const width = box.clientWidth; c.setTransform(scale, 0, 0, scale, 0, 0); c.clearRect(0, 0, width, high); gather();
    const edge = AR ? width - 8 : 8, side = AR ? 'right' : 'left';
    for (const h of heads) { c.fillStyle = colour.raised; pill(0, h.y, width, 24, 4); c.fill(); write(W[h.g], edge, h.y + 12, colour.text, 13, 600, side) }
    for (const r of rows) { c.fillStyle = colour.line; c.fillRect(0, r.y + r.h - 1, width, 1); write(cut(W['row-' + r.k], wide ? 166 : width - 16), edge, wide ? r.mid : r.y + 11, wide ? colour.text : colour.soft, 13, 400, side) }
    if (wide) { write(cut(W['timeline-rules'], 166, 13, 600), edge, 12, colour.text, 13, 600, side); write(W.notes, edge, 42, colour.text, 13, 600, side) }
    c.save(); c.beginPath(); c.rect(x0, 0, x1 - x0, high); c.clip();
    const every = TICKS.find(t => t / (to - from) * (x1 - x0) >= 74) || TICKS[TICKS.length - 1] * Math.ceil((to - from) * 74 / (x1 - x0) / TICKS[TICKS.length - 1]);
    for (let t = Math.ceil(from / every) * every; t <= to; t += every) { const x = px(t), d = t % 86400 === 0; c.fillStyle = colour.line; c.fillRect(x, 83, 1, high - 97); write(d ? day(t) : clock(t, every < 60), clamp(x, x0 + 24, x1 - 24), 74, d ? colour.text : colour.soft, 13, d ? 600 : 400, 'center') }
    const edges = s => [Math.max(x0, px(s[0])), Math.min(x1, Math.max(px(s[1]), px(s[0]) + 3))];
    for (const s of D.files) { const [a, b] = edges(s), mon = s[2] === 'monitor'; if (b <= a) continue; c.fillStyle = mon ? colour.monfill : colour.profill; pill(a, 0, b - a, 24, 3); c.fill(); const text = b - a > 60 ? cut(W[mon ? 'timeline-monitor' : 'timeline-closed'], b - a - 16, 13, 600) : ''; if (text) write(text, AR ? b - 8 : a + 8, 12, mon ? colour.mon : colour.pro, 13, 600, side) }
    for (const r of rows) for (const s of FILES.has(r.k) ? D.files : r.k === 'net' ? D.net : []) if (s[2] !== 'monitor') { const [a, b] = edges(s); if (b > a) hatch(a, r.mid - ROW / 2 + 2, b - a, ROW - 4) }
    c.fillStyle = colour.cline; c.globalAlpha = .6; for (const [t] of D.notes) c.fillRect(px(t), 54, 1, high - 68); c.globalAlpha = 1;
    for (const m of marks) drawMark(m);
    flags = []; for (const [t, text] of D.notes) { const x = px(t), l = flags[flags.length - 1]; if (l && x - l.x < 30) { l.n++; l.last = t; l.text += '\n' + text } else flags.push({ x, t, last: t, n: 1, text }) }
    flags.forEach((g, i) => { const next = Math.min(x1, flags[i + 1] ? flags[i + 1].x - 6 : x1); g.box = null; if (g.x > x1 || next < x0) return;
      if (g.n > 1) { c.font = font(13, 600); const w = c.measureText('' + g.n).width + 12; pill(g.x - 1, 32, w, 20, 3); c.fillStyle = colour.panel; c.fill(); c.strokeStyle = colour.text; c.lineWidth = 1.5; c.stroke(); write('' + g.n, g.x - 1 + w / 2, 42, colour.text, 13, 600, 'center'); g.box = [g.x - 4, g.x + w + 4] }
      else { c.fillStyle = colour.text; c.fillRect(g.x - .75, 32, 1.5, 22); c.beginPath(); c.moveTo(g.x, 33); c.lineTo(g.x + 11, 38); c.lineTo(g.x, 43); c.fill(); const s = next - g.x > 55 ? cut(g.text, next - g.x - 18) : ''; if (s) { c.font = font(); const w = c.measureText(s).width; write(s, g.x + 15 + (AR ? w : 0), 42, colour.text, 13, 400, side) } g.box = [g.x - 4, Math.max(next, g.x + 14)] } });
    c.restore();
    const whole = FULL[1] - FULL[0], l = x0 + (from - FULL[0]) / whole * (x1 - x0), b = x0 + (to - FULL[0]) / whole * (x1 - x0); c.fillStyle = colour.line; pill(x0, high - 6, x1 - x0, 6, 3); c.fill(); c.fillStyle = colour.cline; pill(l, high - 6, Math.max(8, b - l), 6, 3); c.fill();
    range.textContent = stretch(Math.ceil(from), Math.floor(to)) }
  let asked = 0; const paint = () => { if (!asked) asked = requestAnimationFrame(() => { asked = 0; draw() }) };

  const set = (a, b) => { const all = FULL[1] - FULL[0], s = clamp(b - a, Math.min(CLOSEST, all), all); from = clamp((a + b - s) / 2, FULL[0], FULL[1] - s); to = from + s; hover = null; tip.hidden = true; paint() };
  const zoom = (f, x = (x0 + x1) / 2) => { const all = FULL[1] - FULL[0], t = at(x), s = clamp((to - from) / f, Math.min(CLOSEST, all), all), p = (t - from) / (to - from); set(t - s * p, t - s * p + s) };
  const shift = p => { const d = (to - from) * p; set(from + d, to + d) };
  const find = (x, y) => { let best = null, far = 12; for (const m of marks) if (m.box && Math.abs(y - m.y) <= 15) { const d = x < m.box[0] ? m.box[0] - x : x > m.box[1] ? x - m.box[1] : 0; if (d < far) { far = d; best = m } } return best };
  const flag = (x, y) => y > 28 && y < 56 ? flags.find(g => g.box && x >= g.box[0] && x <= g.box[1]) : null;
  const finish = more => { const p = el('p', 'acts'); if (more) p.append(more); p.append(button(W.close, '', () => { chosen = null; panel.hidden = true; paint(); box.focus({ preventScroll: true }) })); panel.append(p); panel.hidden = false; panel.scrollTop = 0; paint() };
  const name = e => e.w || W['no-name'];
  function show(m) {
    chosen = m; tip.hidden = true; panel.textContent = ''; const head = el('p', 'head'), total = m.list.reduce((n, e) => n + e.n, 0), no = m.list.reduce((n, e) => n + (e.no ? e.n : 0), 0);
    head.append(el('b', '', W['row-' + m.k]), time(stretch(m.a, m.end)), el('span', '', fill('requests', { n: total }) + (no ? W.comma + fill('refused-n', { n: no }) : ''))); panel.append(head);
    const same = new Map(); for (const e of m.list) { const key = [e.w, e.p, e.no, e.did].join('|'), o = same.get(key); if (o) o.n += e.n; else same.set(key, { ...e }) }
    const list = el('ul'), all = [...same.values()]; for (const e of all.slice(0, 200)) { const li = el('li'), b = el('bdi', '', name(e)); li.append(time(when(e.a)), b, el('span', 'soft', many(e.n) + (e.did ? W.comma + W['wanted-' + e.did] : ''))); if (e.no) li.append(el('span', 'no', W.refused)); if (e.p) { const p = el('bdi', 'path', e.p); p.dir = 'ltr'; li.append(p) } list.append(li) }
    panel.append(list); if (all.length > 200) panel.append(el('p', 'soft', fill('more-files', { n: all.length - 200 })));
    finish(m.last > m.a && to - from > CLOSEST * 1.01 ? button(W['zoom-here'], '', () => { const s = Math.max(CLOSEST, (m.last - m.a) * 1.25), q = (m.a + m.last) / 2; panel.hidden = true; chosen = null; set(q - s / 2, q + s / 2); box.focus({ preventScroll: true }) }) : null) }
  function press(x, y) { const g = flag(x, y), m = find(x, y);
    if (g && g.n > 1 && g.last > g.t) { const s = (g.last - g.t) * 1.3; return set(g.t - s * .1, g.t + s) }
    if (g) { chosen = null; panel.textContent = ''; const p = el('p', 'head'); p.append(el('b', '', g.text), time(when(g.t))); panel.append(p); return finish(null) }
    if (m) show(m); else if (!panel.hidden) { chosen = null; panel.hidden = true; paint() } }
  function showTip(x, m) { tip.hidden = !m; if (!m) return; tip.textContent = ''; const n = m.list.length; tip.append(el('b', '', n === 1 ? name(m.list[0]) : fill('entries', { n })), el('span', '', stretch(m.a, m.end)), el('span', '', W['row-' + m.k] + (m.no ? W.comma + (n === 1 ? W.refused : fill('refused-n', { n: m.no })) : '')));
    const w = tip.offsetWidth, h = tip.offsetHeight; tip.style.left = clamp(x - w / 2, 4, box.clientWidth - w - 4) + 'px'; tip.style.top = (m.y - h - 18 > 0 ? m.y - h - 18 : m.y + 20) + 'px' }

  const held = new Map(); let moved = false, grip = null; const spot = e => { const r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] };
  const hold = () => { const p = [...held.values()]; grip = p.length > 1 ? { t: at((p[0][0] + p[1][0]) / 2), d: Math.max(20, Math.abs(p[0][0] - p[1][0])), span: to - from } : p.length ? { t: at(p[0][0]), x: p[0][0] } : null };
  canvas.onpointerdown = e => { if (e.button) return; held.set(e.pointerId, spot(e)); moved = held.size > 1; hold(); tip.hidden = true };
  canvas.onpointermove = e => { const p = spot(e); if (!held.has(e.pointerId)) { if (e.pointerType === 'mouse') { const m = find(...p); canvas.style.cursor = m || flag(...p) ? 'pointer' : 'grab'; if (m !== hover) { hover = m; showTip(p[0], m); paint() } } return }
    held.set(e.pointerId, p); const all = [...held.values()];
    if (all.length > 1) { moved = true; const mid = (all[0][0] + all[1][0]) / 2, d = Math.max(20, Math.abs(all[0][0] - all[1][0])), s = clamp(grip.span * grip.d / d, CLOSEST, FULL[1] - FULL[0]), a = grip.t - s * (mid - x0) / (x1 - x0); set(a, a + s) }
    else if (moved || Math.abs(p[0] - grip.x) > 5) { if (!moved) { moved = true; try { canvas.setPointerCapture(e.pointerId) } catch { } canvas.style.cursor = 'grabbing' } const s = to - from, a = grip.t - s * (p[0] - x0) / (x1 - x0); set(a, a + s) } };
  const letGo = (e, tap) => { if (!held.delete(e.pointerId)) return; if (!held.size) { if (tap && !moved) press(...spot(e)); canvas.style.cursor = 'grab' } else hold() };
  canvas.onpointerup = e => letGo(e, true); canvas.onpointercancel = e => letGo(e, false); canvas.onpointerleave = e => { if (held.has(e.pointerId) && !moved) letGo(e, false); hover = null; tip.hidden = true; paint() };
  canvas.ondblclick = e => zoom(2.5, spot(e)[0]); box.onpointerdown = () => box.focus({ preventScroll: true });
  // the wheel moves the page until the timeline was clicked; a pinch on a touchpad always zooms
  box.addEventListener('wheel', e => { const sideways = e.shiftKey ? e.deltaY : Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : 0, unit = e.deltaMode ? 16 : 1; if (sideways) { e.preventDefault(); return shift(sideways * unit / (x1 - x0)) }
    if (!e.ctrlKey && (document.activeElement !== box || e.deltaY > 0 && to - from >= (FULL[1] - FULL[0]) * .999)) return; e.preventDefault(); zoom(Math.exp(-e.deltaY * unit * (e.ctrlKey ? .01 : .0022)), clamp(spot(e)[0], x0, x1)) }, { passive: false });
  const next = d => { const seen = marks.filter(m => m.box && m.a >= from && m.a <= to).sort((p, q) => p.y - q.y || p.a - q.a); if (!seen.length) return; const i = chosen ? seen.findIndex(m => m.k === chosen.k && m.a === chosen.a) : -1; show(seen[i < 0 ? d > 0 ? 0 : seen.length - 1 : (i + d + seen.length) % seen.length]) };
  box.onkeydown = e => { if (e.ctrlKey || e.altKey || e.metaKey) return; const act = { ArrowLeft: () => shift(-.2), ArrowRight: () => shift(.2), '+': () => zoom(2), '=': () => zoom(2), '-': () => zoom(.5), 0: () => set(...FULL), Home: () => set(...FULL), n: () => next(1), N: () => next(1), p: () => next(-1), P: () => next(-1), Escape: () => { chosen = null; panel.hidden = true; paint() } }[e.key]; if (act) { e.preventDefault(); act() } };

  // the same as a table, in parts so that a long log doesn't stop the browser
  const more = document.querySelector('details.whole'), body = more.querySelector('tbody'); let done = 0; const next500 = button(W['show-more'], '', () => fillTable());
  const fillTable = () => { for (const e of events.slice(done, done += 500)) { const r = el('tr'), td = el('td'), what = el('td'); td.append(time(stretch(e.a, e.b))); what.append(el('bdi', '', name(e))); if (e.p) { const p = el('bdi', 'path', ' ' + e.p); p.dir = 'ltr'; what.append(p) } r.append(td, el('td', '', W['row-' + e.k]), what, el('td', '', many(e.n) + (e.did ? W.comma + W['wanted-' + e.did] : '') + (e.no ? W.comma + W.refused : ''))); body.append(r) } if (done < events.length) more.append(next500); else next500.remove() };
  more.addEventListener('toggle', () => { if (more.open && !done) fillTable() });

  // the data as a file of its own, in words instead of numbers; it is made here, from what is in this page
  const iso = t => new Date(t * 1000).toISOString().slice(0, 19), save = document.getElementById('json'); save.hidden = false;
  save.onclick = () => {
    const spans = list => list.map(s => ({ from: iso(s[0]), to: iso(s[1]), shows: s[2] === 'monitor' ? 'monitor' : 'only what was refused' }));
    const out = { app: D.app, made: D.made, siyaji: D.version, clock: 'local time of that PC', 'names-shortened': D.short, 'only-a-part': D.part, from: iso(FULL[0]), to: iso(FULL[1]),
      entries: events.map(e => ({ from: iso(e.a), to: iso(e.b), kind: e.k, name: e.w, ...(e.p && { path: e.p }), ...(e.did && { wanted: e.did }), times: e.n, refused: e.no })), 'files-recorded': spans(D.files), 'connections-recorded': spans(D.net), notes: D.notes.map(([t, text]) => ({ time: iso(t), text })) };
    const a = el('a'), address = URL.createObjectURL(new Blob([JSON.stringify(out, null, 1)], { type: 'application/json' })); a.href = address; a.download = `siyaji-${D.file}-${D.made}.json`; a.click(); setTimeout(() => URL.revokeObjectURL(address), 60000) };

  new ResizeObserver(() => { if (box.clientWidth) { layout(); forZoom = 0; draw() } }).observe(box);
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { layout(); draw() });
})();
