/* The report's timelines. Each <div class="timeline" data-app="codex"> becomes one, from report.json, which tools/timeline.py makes from Siyaji's log.
   Times are the test PC's own clock and are only compared with each other, so they are read as if they were UTC. Time runs left to right, in Arabic too.
   Nothing from report.json is ever put into the page as HTML: names of files and addresses are text. */
(() => {
  const places = [...document.querySelectorAll('.timeline[data-app]')]; if (!places.length) return;
  const AR = document.documentElement.lang === 'ar', L = AR ? 1 : 0, still = matchMedia('(prefers-reduced-motion: reduce)');
  const W = { // English, Arabic
    steps: ['What we did', 'ما فعلناه'], files: ['Filter 1: files', 'المرشّح 1: الملفات'], conns: ['Filter 2: connections', 'المرشّح 2: الاتصالات'], facts: ['Filter 3: questions about the PC', 'المرشّح 3: الأسئلة عن الجهاز'],
    project: ['The opened project', 'المشروع المفتوح'], others: ['Other projects', 'مشاريع أخرى'], ai: ['Other AI and coding tools', 'أدوات برمجة وذكاء اصطناعي'], browser: ['Browser data', 'بيانات المتصفح'], keys: ['Keys', 'المفاتيح'],
    personal: ['Personal folders', 'المجلدات الشخصية'], net: ['Addresses', 'العناوين'], fact: ['Questions', 'الأسئلة'], name: ['Names looked up', 'أسماء بحث عنها'], cdn: ['s-cdn.anthropic.com', 's-cdn.anthropic.com'], after: ['After its window was closed', 'بعد إغلاق نافذته'], left: ['Programs still running', 'برامج ظلت تعمل'],
    app: ['the app', 'التطبيق'], agent: ['the agent', 'الوكيل'], refused: ['refused', 'مرفوض'], working: ['The agent works', 'الوكيل يعمل'],
    monitor: ['Monitor mode: nothing refused', 'وضع المراقبة: لا يُرفض شيء'], closed: ['All closed but one project', 'كل شيء مغلق إلا مشروعًا'], list: ['A network list alone: files and questions allowed', 'قائمة شبكة وحدها: الملفات والأسئلة مسموحة'], three: ['All three filters: a list, and one project open', 'المرشّحات الثلاثة: قائمة، ومشروع واحد مفتوح'], off: ['The app was closed', 'كان التطبيق مغلقًا'], none: ['not recorded yet', 'لم يكن يُسجَّل بعد'], free: ['allowed here, so not written down', 'مسموح هنا، لذلك لا يُكتب'],
    inn: ['Zoom in', 'تكبير'], out: ['Zoom out', 'تصغير'], all: ['Whole test', 'الاختبار كله'], prev: ['Step before', 'الخطوة السابقة'], next: ['Next step', 'الخطوة التالية'], jump: ['Jump to a step', 'انتقل إلى خطوة'],
    about: ['about', 'نحو'], close: ['Close', 'إغلاق'], here: ['Zoom in here', 'كبّر هنا'], times: ['times', 'مرة'], changed: ['changed', 'غُيِّر'], moved: ['moved or renamed', 'نُقل أو أُعيدت تسميته'],
    more: ['more. Zoom in to see them.', 'أخرى. كبّر لتراها.'], step: ['Step', 'الخطوة'], start: ['Before the first step', 'قبل الخطوة الأولى'], nothing: ['Nothing of these kinds', 'لا شيء من هذه الأنواع'],
    fail: ['The timeline could not be loaded. The tables on this page say the same in short.', 'تعذّر تحميل الخط الزمني. والجداول في هذه الصفحة تقول الشيء نفسه باختصار.'],
    made: ['Made-up data, only to test this page.', 'بيانات مصطنعة، لاختبار هذه الصفحة فقط.'],
    hint: ['Drag to move. Pinch, or click the timeline and turn the wheel, to zoom. Keys: arrows, + and −, 0 for the whole test, N and P for the next and previous mark.',
      'اسحب للتحريك. وللتكبير باعد بين إصبعين، أو انقر الخط الزمني ثم أدر العجلة. المفاتيح: الأسهم، و+ و−، و0 للاختبار كله، وN وP للعلامة التالية والسابقة.'],
    label: ['Timeline. All of it is also in the table below it.', 'خط زمني. وكل ما فيه موجود أيضًا في الجدول تحته.'] };
  const NAMES = { 'your own network': 'الشبكة المحلية', 'the local network': 'الشبكة المحلية', 'an error reporting service': 'خدمة لتقارير الأخطاء', 'error reports of web pages': 'تقارير أخطاء صفحات الويب', 'a logging service': 'خدمة لتسجيل الأحداث', 'a web host': 'شركة لاستضافة المواقع' };
  const w = k => W[k][L], NUM = new Intl.NumberFormat('en'), num = n => NUM.format(n), few = n => n < 1000 ? '' + n : n < 1e4 ? (n / 1000).toFixed(1).replace('.0', '') + 'k' : Math.round(n / 1000) + 'k';
  const many = n => AR ? `${num(n)} ${n === 1 ? 'مرة واحدة' : 'مرة'}`.replace('1 مرة واحدة', 'مرة واحدة') : n === 1 ? 'once' : n === 2 ? 'twice' : `${num(n)} times`;
  const things = n => AR ? `${num(n)} ${n >= 3 && n <= 10 ? 'سجلات' : 'سجلًا'}`.replace(/^1 .*/, 'سجل واحد').replace(/^2 .*/, 'سجلان') : n === 1 ? '1 entry' : `${num(n)} entries`;
  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e };
  const button = (text, name, act) => { const b = el('button', '', text); b.type = 'button'; if (name) { b.setAttribute('aria-label', name); b.title = name } b.onclick = act; return b };
  const two = n => ('' + n).padStart(2, '0'), clockOf = (t, sec = true) => { const d = new Date(t); return `${two(d.getUTCHours())}:${two(d.getUTCMinutes())}${sec ? ':' + two(d.getUTCSeconds()) : ''}` };
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const GROUPS = [['files', ['project', 'others', 'ai', 'browser', 'keys', 'personal']], ['conns', ['net', 'name', 'cdn']], ['facts', ['fact']], ['after', ['left']]], KNOWN = new Set(GROUPS.flatMap(g => g[1])), FILES = new Set(GROUPS[0][1]);
  const TICKS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 14400].map(s => s * 1000), CLOSEST = 20000, APART = 46;
  const bar = (c, x, y, wide, high, r) => { c.beginPath(); c.roundRect(x, y, wide, high, r) };

  function timeline(root, app, names) {
    // data-states on the page: from when on something else was set than the steps' mode says, as "time state, time state"
    const states = (root.dataset.states || '').split(',').filter(Boolean).map(s => s.trim().split(' ')).map(([t, mode]) => ({ t: Date.parse(t + 'Z'), mode })).sort((a, b) => a.t - b.t);
    // a long pause with the app closed is drawn as five minutes: everything below counts in drawn time, and only the clocks turn it back
    const pauses = []; states.forEach((s, i) => { const n = states[i + 1]; if (s.mode === 'off' && n && n.t - s.t > 1200000) pauses.push({ a: s.t, b: n.t, left: 300000 }) });
    const drawn = t => { let cut = 0; for (const p of pauses) { if (t >= p.b) cut += p.b - p.a - p.left; else if (t > p.a) return p.a - cut + (t - p.a) * p.left / (p.b - p.a) } return t - cut };
    const real = t => { for (const p of pauses) { const a = p.a; if (t <= a) return t; if (t < a + p.left) return a + (t - a) * (p.b - a) / p.left; t += p.b - a - p.left } return t };
    const ms = t => drawn(Date.parse(t + 'Z')), clock = (t, sec) => clockOf(real(t), sec);
    const word = e => { if (e.k === 'fact') return names[e.w] ? names[e.w][AR ? 'ar' : 'en'] : e.w; if (AR && e.k === 'net') for (const n in NAMES) if (e.w.includes(n)) return e.w.replace(', ' + n, '، ' + NAMES[n]).replace(n, NAMES[n]); return e.w };
    // one name has a row of its own: it looks like the maker's and leads to another company
    const events = app.events.map(e => ({ ...e, k: e.k === 'name' && e.w === 's-cdn.anthropic.com' ? 'cdn' : e.k, a: ms(e.a), b: ms(e.b) })).filter(e => KNOWN.has(e.k)).sort((p, q) => p.a - q.a);
    const steps = app.steps.map((s, i) => ({ ...s, i, a: ms(s.t), b: s.end ? ms(s.end) : 0, text: s[AR ? 'ar' : 'en'] }));
    const namesFrom = app['names-from'] ? ms(app['names-from']) : 0, here = new Set(events.map(e => e.k)), range_ = list => { const v = list.map(e => +e.w), a = Math.min(...v), b = Math.max(...v); return a === b ? '' + a : `${a}–${b}` };
    let factsFrom = app['facts-from'] ? ms(app['facts-from']) : 0;
    const first = Math.min(steps[0].a, events.length ? events[0].a : Infinity), last = Math.max(...steps.map(s => s.b || s.a), events.reduce((m, e) => Math.max(m, e.b), 0)), pad = (last - first) * .015 + 2000;
    if (factsFrom - first < 60000) factsFrom = 0;   // there from the start
    const FULL = [first - pad, last + pad]; let [from, to] = FULL, chosen = null, hover = null, step = -1;
    // what was open and allowed, from one change to the next
    // a test may run past midnight: times of another day carry it
    const date = t => { const d = new Date(real(t)); return AR ? `${d.getUTCDate()}/${d.getUTCMonth() + 1}` : `${d.getUTCDate()} ${['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][d.getUTCMonth()]}` }, when = (t, sec = true) => (date(t) === date(first) ? '' : date(t) + ' ') + clock(t, sec);
    const spans = []; { let mode = 'monitor', open = ''; const changes = [...steps, ...states.map(s => ({ a: drawn(s.t), mode: s.mode }))].sort((p, q) => p.a - q.a); for (const s of changes) if (s.mode || s.open) { mode = s.mode || mode; open = s.open || open; if (spans.length) spans[spans.length - 1].b = s.a; spans.push({ a: spans.length ? s.a : FULL[0], b: FULL[1], mode, open }) } }

    // the parts around the picture
    root.textContent = '';
    const tools = el('div', 'tools'), pick = el('select'), range = el('output', 'range'), box = el('div', 'picture'), canvas = el('canvas'), tip = el('div', 'tip'), panel = el('div', 'found'), c = canvas.getContext('2d');
    pick.setAttribute('aria-label', w('jump')); pick.append(new Option(w('jump'), -1)); steps.forEach(s => pick.append(new Option(`${s.i + 1}. ${when(s.a, false)}  ${s.text}`, s.i)));
    pick.onchange = () => toStep(+pick.value);
    const zoomers = el('span', 'pair'), jumpers = el('span', 'pair jump');
    zoomers.append(button('−', w('out'), () => zoom(.5)), button('+', w('inn'), () => zoom(2)), button(w('all'), '', () => { step = -1; pick.value = -1; go(...FULL) }));
    jumpers.append(button('‹', w('prev'), () => toStep(Math.max(0, step - 1))), pick, button('›', w('next'), () => toStep(Math.min(steps.length - 1, step + 1)))); jumpers.dir = 'ltr'; pick.dir = AR ? 'rtl' : 'ltr';
    range.dir = 'ltr'; tools.append(zoomers, jumpers, range);
    box.tabIndex = 0; box.setAttribute('role', 'application'); box.setAttribute('aria-label', w('label') + ' ' + w('hint')); canvas.setAttribute('aria-hidden', 'true'); tip.hidden = panel.hidden = true; tip.setAttribute('aria-hidden', 'true'); panel.setAttribute('aria-live', 'polite');
    box.append(canvas, tip); root.append(tools, box, panel, el('p', 'small', w('hint')));

    // the places of everything: wide screens have the names beside the rows, phones above them
    let wide, x0, x1, high, rows, heads, colour = {}, scale = 1;
    const both = new Set(events.filter(e => e.who === 'agent').map(e => e.k));
    const layout = () => {
      const width = box.clientWidth; wide = width >= 720; const side = wide ? 184 : 0; x0 = AR ? 6 : side + 6; x1 = width - (AR ? side : 0) - 6; rows = []; heads = [];
      let y = 92; for (const [g, kinds] of GROUPS) { heads.push({ g, y }); y += 30; for (const k of kinds) { if ((k === 'cdn' || k === 'left') && !here.has(k)) continue; const name = wide ? 0 : 20, lanes = both.has(k) ? 2 : 1, h = name + lanes * 24 + 8; rows.push({ k, y, h, top: y + name + 4, lanes }); y += h } y += 8 }
      high = y + 12; canvas.style.height = high + 'px'; scale = Math.min(3, devicePixelRatio || 1); canvas.width = width * scale; canvas.height = high * scale;
      const s = getComputedStyle(root); for (const k of ['bg', 'panel', 'raised', 'line', 'cline', 'text', 'soft', 'app', 'agent', 'no', 'in']) colour[k] = s.getPropertyValue('--' + k).trim() };
    const px = t => x0 + (t - from) / (to - from) * (x1 - x0), at = x => from + (x - x0) / (x1 - x0) * (to - from);

    // events that would touch become one mark; worked out from the start of the test, so that moving does not change the groups
    let marks = [], forZoom = 0;
    const gather = () => {
      const per = (x1 - x0) / (to - from); if (Math.abs(per - forZoom) < per * 1e-6) return; forZoom = per; marks = [];
      const open = {}; for (const e of events) { const key = e.k + e.who, m = open[key]; if (m && (e.a - m.a) * per < APART) { m.list.push(e); m.last = Math.max(m.last, e.a) } else marks.push(open[key] = { a: e.a, last: e.a, k: e.k, who: e.who, list: [e] }) }
      const byKind = Object.fromEntries(rows.map(r => [r.k, r]));
      for (const m of marks) { const r = byKind[m.k]; m.y = r.top + 12 + (m.who === 'agent' ? 24 : 0); m.no = m.list.reduce((n, e) => n + (e.no ? 1 : 0), 0); m.end = m.list.reduce((n, e) => Math.max(n, e.b), 0) } };

    const font = (size, weight = 400) => `${weight} ${size}px "Segoe UI",system-ui,Tahoma,sans-serif`;
    const write = (text, x, y, color, size = 13, weight = 400, align = 'left') => { c.font = font(size, weight); c.fillStyle = color; c.textAlign = align; c.textBaseline = 'middle'; c.direction = AR ? 'rtl' : 'ltr'; c.fillText(text, x, y) };
    const cut = (text, room, size = 13, weight = 400) => { c.font = font(size, weight); if (c.measureText(text).width <= room) return text; let n = text.length; while (n > 3 && c.measureText(text.slice(0, n) + '…').width > room) n -= Math.ceil(n / 12); return n > 3 ? text.slice(0, n) + '…' : '' };
    const hatch = (x, y, wid, h, color) => { c.save(); c.beginPath(); c.rect(x, y, wid, h); c.clip(); c.strokeStyle = color; c.lineWidth = 1; c.beginPath(); for (let i = Math.floor((x - h) / 7) * 7; i < x + wid; i += 7) { c.moveTo(i, y + h); c.lineTo(i + h, y) } c.stroke(); c.restore() };
    // refused: an empty shape with a bar through it, so that it differs without its colour too
    const sign = (x, y, who, r = 6.5) => { c.lineWidth = 2.2; c.strokeStyle = colour.no; c.fillStyle = colour.panel; if (who === 'agent') bar(c, x - r, y - r, 2 * r, 2 * r, 2); else { c.beginPath(); c.arc(x, y, r, 0, 7) } c.fill(); c.stroke(); c.beginPath(); c.moveTo(x - r * .7, y + r * .7); c.lineTo(x + r * .7, y - r * .7); c.stroke() };

    function drawMark(m) {
      const x = px(m.a), n = m.list.length, tone = colour[m.who], on = m === hover || chosen && m.k === chosen.k && m.who === chosen.who && m.a === chosen.a;
      const end = Math.min(x1, px(m.end)); if (end - x > 8) { c.fillStyle = tone; c.globalAlpha = .35; c.fillRect(Math.max(x0, x), m.y + 9, end - Math.max(x0, x), 2); c.globalAlpha = 1 }
      if (x < x0 - 30 || x > x1 + 6) { m.box = null; return }
      let wid = 15; if (m.k === 'left') { // not a request but a count, so it looks different
        const text = range_(m.list); c.font = font(12, 600); wid = Math.max(22, c.measureText(text).width + 12); const left = Math.min(x - 7, x1 + 5 - wid); c.fillStyle = colour.raised; c.strokeStyle = colour.text; c.lineWidth = 1.5; bar(c, left, m.y - 10, wid, 20, 4); c.fill(); c.stroke(); c.fillStyle = colour.text; c.textAlign = 'center'; c.textBaseline = 'middle'; c.direction = 'ltr'; c.fillText(text, left + wid / 2, m.y + .5); m.box = [left - 3, left + wid + 3] }
      else if (n === 1) { c.lineWidth = 2; c.strokeStyle = colour.panel; c.fillStyle = tone; if (m.no) sign(x, m.y, m.who); else { if (m.who === 'agent') bar(c, x - 6, m.y - 6, 12, 12, 2); else { c.beginPath(); c.arc(x, m.y, 6, 0, 7) } c.fill(); c.stroke() } m.box = [x - 12, x + 12] }
      else {
        const text = few(n), allNo = m.no === n; c.font = font(12, 600); const t = c.measureText(text).width; wid = Math.max(20, t + 12); let left = x - 7; if (to >= FULL[1] - 1) left = Math.min(left, x1 + 5 - wid - (allNo ? 13 : m.no ? 6 : 0)); // the last ones stay whole
        if (allNo) { c.fillStyle = colour.panel; c.strokeStyle = colour.no; c.lineWidth = 2; bar(c, left, m.y - 9, wid + 13, 18, m.who === 'agent' ? 3 : 9); c.fill(); c.stroke(); sign(left + 9, m.y, m.who, 4.2); c.font = font(12, 600); c.fillStyle = colour.no; c.textAlign = 'center'; c.textBaseline = 'middle'; c.direction = 'ltr'; c.fillText(text, left + 15 + (wid - 4) / 2, m.y + .5); wid += 13 }
        else { c.fillStyle = tone; c.strokeStyle = colour.panel; c.lineWidth = 2; bar(c, left, m.y - 9, wid, 18, m.who === 'agent' ? 3 : 9); c.stroke(); c.fill(); c.fillStyle = colour.in; c.textAlign = 'center'; c.textBaseline = 'middle'; c.direction = 'ltr'; c.fillText(text, left + wid / 2, m.y + .5); if (m.no) { sign(left + wid + 1, m.y - 6, m.who, 4.2); wid += 6 } }
        m.box = [left - 3, left + wid + 3] }
      if (on) { c.strokeStyle = colour.text; c.lineWidth = 2; bar(c, m.box[0] - 1, m.y - 12, m.box[1] - m.box[0] + 2, 24, 7); c.stroke() } }

    let badges = [];
    function draw() {
      const width = box.clientWidth; c.setTransform(scale, 0, 0, scale, 0, 0); c.clearRect(0, 0, width, high); gather();
      c.save(); c.beginPath(); c.rect(x0 - 6, 0, x1 - x0 + 12, high); c.clip();
      // the agent at work, and the times
      for (const s of steps) if (s.b && s.b > from && s.a < to) { c.fillStyle = colour.agent; c.globalAlpha = .1; c.fillRect(px(s.a), 26, px(s.b) - px(s.a), high - 38); c.globalAlpha = 1 }
      const every = TICKS.find(t => t / (to - from) * (x1 - x0) >= (every1(to - from) ? 74 : 56)) || TICKS[TICKS.length - 1];
      for (let r = Math.ceil(real(from) / every) * every; r <= real(to); r += every) { if (pauses.some(p => r > p.a && r < p.b)) continue; const t = drawn(r), x = px(t); c.fillStyle = colour.line; c.fillRect(x, 84, 1, high - 96); const midnight = r % 864e5 === 0; write(midnight ? date(t) : clock(t, every < 60000), clamp(x, x0 + 22, x1 - 22), 74, midnight ? colour.text : colour.soft, 12, midnight ? 600 : 400, 'center') }
      // what was allowed
      for (const s of spans) { const a = Math.max(x0 - 6, px(s.a)), b = Math.min(x1 + 6, px(s.b)); if (b <= a) continue; c.fillStyle = colour.raised; c.fillRect(a, 0, b - a - 1, 22); const shut = s.mode === 'closed' || s.mode === 'three'; if (shut) hatch(a, 0, b - a - 1, 22, colour.cline);
        if (s.mode === 'off') { c.fillStyle = colour.cline; c.globalAlpha = .28; c.fillRect(a, 0, b - a - 1, high - 12); c.globalAlpha = 1 }
        const text = cut(w(s.mode) + (s.open && s.mode !== 'off' && s.mode !== 'list' ? ' · ' + s.open : ''), b - a - 16, 12, 600); if (text) { c.font = font(12, 600); const tw = c.measureText(text).width; if (shut) { c.fillStyle = colour.raised; c.fillRect(a + 3, 2, tw + 10, 18) } write(text, a + 8 + (AR ? tw : 0), 11.5, colour.text, 12, 600, AR ? 'right' : 'left') } }
      // our steps: numbers, and words where there is room
      badges = []; for (const s of steps) { const x = px(s.a), l = badges[badges.length - 1]; if (l && x - l.x < (l.to > l.s ? 44 : 27)) { l.to = s.i; l.end = s.a } else badges.push({ x, s: s.i, to: s.i, a: s.a, end: s.a }) }
      badges.forEach((b, i) => { const next = badges[i + 1], s = steps[b.x < x0 ? b.to : b.s]; if (b.x < x0 && (!next || next.x > x0 + 40)) { b.x = x0 + 11; b.s = b.to; b.gone = true } // the step that goes on stays in sight
        const x = b.x; if (x > x1 + 20 || (next ? next.x : x1) < x0 - 20) { b.box = null; return }
        c.fillStyle = colour.cline; c.globalAlpha = .55; if (!b.gone) { c.fillRect(x - .5, 58, 1, 8); c.fillRect(x - .5, 84, 1, high - 96) } c.globalAlpha = 1;
        const text = b.to > b.s ? `${b.s + 1}–${b.to + 1}` : '' + (b.s + 1), agent = b.to === b.s && s.who === 'agent'; c.font = font(12, 600); const wid = Math.max(22, c.measureText(text).width + 12), left = x - 11;
        c.fillStyle = agent ? colour.agent : colour.panel; c.strokeStyle = agent ? colour.agent : colour.text; c.lineWidth = 1.5; bar(c, left, 32, wid, 22, agent ? 3 : 11); c.fill(); c.stroke(); c.fillStyle = agent ? colour.in : colour.text; c.textAlign = 'center'; c.textBaseline = 'middle'; c.direction = 'ltr'; c.fillText(text, left + wid / 2, 43.5); b.box = [left - 3, left + wid + 3];
        if (b.s === b.to) { const room = (next ? next.x - 14 : x1) - left - wid - 6, t = room > 46 ? cut(s.text, room) : ''; if (t) { c.font = font(13); const tw = c.measureText(t).width; write(t, left + wid + 6 + (AR ? tw : 0), 43.5, colour.text, 13, 400, AR ? 'right' : 'left') } } });
      // the rows
      for (const r of rows) { c.fillStyle = colour.line; c.fillRect(x0 - 6, r.y + r.h - 1, x1 - x0 + 12, 1);
        // stretches without a record: before the third filter existed, and the allowed project while all else is closed (the log then has only what was refused)
        const blank = (a, b, text) => { a = Math.max(x0 - 6, a); b = Math.min(x1 + 6, b); if (b <= a) return; const top = r.top - 1, h = r.lanes * 24 + 2; c.fillStyle = colour.raised; c.fillRect(a, top, b - a, h); hatch(a, top, b - a, h, colour.line); const t = cut(text, b - a - 14, 12.5); if (t) { c.font = font(12.5); const tw = c.measureText(t).width; c.fillStyle = colour.raised; c.fillRect((AR ? b - 8 - tw : a + 8) - 4, top + h / 2 - 9, tw + 8, 18); write(t, AR ? b - 8 : a + 8, top + h / 2, colour.soft, 12.5, 400, AR ? 'right' : 'left') } };
        if ((r.k === 'name' || r.k === 'cdn') && namesFrom > from && namesFrom - first > 60000) blank(x0 - 6, px(namesFrom), w('none'));
        if (r.k === 'fact' && factsFrom > from) blank(x0 - 6, px(factsFrom), w('none'));
        if (r.k === 'project') for (const s of spans) if (s.mode === 'closed' || s.mode === 'three') blank(px(s.a), px(s.b), w('free'));
        if (FILES.has(r.k)) for (const s of spans) if (s.mode === 'list') blank(px(s.a), px(s.b), r.k === 'project' ? w('free') : '');
        if (r.k === 'net') for (const s of spans) if (s.mode === 'list' || s.mode === 'three') blank(px(s.a), px(s.b), '') }
      c.fillStyle = colour.panel; for (const m of marks) if (m.a <= to && m.end >= from - 60000) drawMark(m); else m.box = null;
      c.restore();
      // the names
      const edge = AR ? width - 4 : 4, side = AR ? 'right' : 'left';
      if (wide) { write(w('steps'), edge, 43.5, colour.text, 14, 600, side); }
      for (const h of heads) { c.fillStyle = colour.raised; c.fillRect(0, h.y + 2, width, 24); write(w(h.g), edge + (AR ? -4 : 4), h.y + 14.5, colour.text, 13.5, 600, side) }
      for (const r of rows) if (wide) write(cut(w(r.k), 172, 13.5), edge + (AR ? -4 : 4), r.y + r.h / 2, colour.text, 13.5, 400, side); else write(w(r.k), edge, r.y + 13, colour.soft, 13, 400, side);
      // where we are in the whole test
      const whole = FULL[1] - FULL[0], l = x0 + (from - FULL[0]) / whole * (x1 - x0), b = x0 + (to - FULL[0]) / whole * (x1 - x0); c.fillStyle = colour.line; bar(c, x0, high - 7, x1 - x0, 5, 3); c.fill(); c.fillStyle = colour.cline; bar(c, l, high - 7, Math.max(6, b - l), 5, 3); c.fill();
      range.textContent = `${when(Math.max(from, first))} – ${when(Math.min(to, last))}` }
    const every1 = span => span < 15 * 60000;
    let asked = 0; const paint = () => { if (!asked) asked = requestAnimationFrame(() => { asked = 0; draw() }) };

    // moving and zooming
    let run = 0; const set = (a, b) => { const span = clamp(b - a, CLOSEST, FULL[1] - FULL[0]); a = clamp((a + b - span) / 2, FULL[0], FULL[1] - span); from = a; to = a + span; hover = null; tip.hidden = true; paint() };
    const go = (a, b) => { cancelAnimationFrame(run); if (still.matches) return set(a, b); const f = from, t = to, start = performance.now(); const move = n => { const p = clamp((n - start) / 260, 0, 1), q = 1 - (1 - p) ** 3; set(f + (a - f) * q, t + (b - t) * q); if (p < 1) run = requestAnimationFrame(move) }; run = requestAnimationFrame(move) };
    const around = (f, x) => { const t = at(x), span = clamp((to - from) / f, CLOSEST, FULL[1] - FULL[0]), p = (t - from) / (to - from); return [t - span * p, t - span * p + span] };
    const inside = (a, b) => { const span = clamp(b - a, CLOSEST, FULL[1] - FULL[0]); a = clamp(a, FULL[0], FULL[1] - span); return [a, a + span] };
    const zoom = (f, x = (x0 + x1) / 2) => go(...inside(...around(f, x)));
    const shift = part => go(...inside(from + (to - from) * part, to + (to - from) * part));
    const toStep = i => { if (i < 0 || !steps[i]) return; step = i; pick.value = i; const s = steps[i], n = steps[i + 1], end = s.b || (n ? n.a : last), span = clamp(end - s.a, 60000, 20 * 60000); go(...inside(s.a - span * .08, s.a + span * 1.04)); showStep(s) };

    // what is under the pointer
    const find = (x, y) => { let best = null, far = 1e9; for (const m of marks) if (m.box && Math.abs(y - m.y) <= 14) { const d = x < m.box[0] ? m.box[0] - x : x > m.box[1] ? x - m.box[1] : 0; if (d < 12 && d < far) { far = d; best = m } } return best };
    const badge = (x, y) => y >= 26 && y <= 60 ? badges.find(b => b.box && x >= b.box[0] && x <= b.box[1]) : null;
    const span = m => { const a = when(m.a), b = when(m.end); return a === b ? a : `${a} – ${b}` }, filter = k => FILES.has(k) ? w('files') : k === 'fact' ? w('facts') : k === 'left' ? w('after') : w('conns'), running = list => AR ? `${range_(list)} من برامجه ظلت تعمل` : `${range_(list)} of its programs went on`;
    const time = text => { const b = el('bdi', 'time', text); b.dir = 'ltr'; return b };
    function showTip(x, y, m) {
      tip.hidden = !m; if (!m) return; tip.textContent = ''; const n = m.list.length, e = m.list[0];
      tip.append(el('b', '', m.k === 'left' ? running(m.list) : n === 1 ? word(e) : things(n)), time(span(m)), el('span', '', `${w(m.k)}${m.k === 'left' ? '' : ', ' + w(m.who)}${m.no ? ', ' + w('refused') + (n > 1 ? ': ' + num(m.no) : '') : ''}`)); tip.firstChild.dir = 'auto';
      const wid = tip.offsetWidth, h = tip.offsetHeight; tip.style.left = clamp(x - wid / 2, 4, box.clientWidth - wid - 4) + 'px'; tip.style.top = (m.y - h - 18 > 0 ? m.y - h - 18 : m.y + 20) + 'px' }
    const finish = more => { const row = el('p', 'acts'); if (more) row.append(more); row.append(button(w('close'), '', () => { chosen = null; panel.hidden = true; paint(); box.focus({ preventScroll: true }) })); panel.append(row); panel.hidden = false; panel.scrollTop = 0; paint() };
    function show(m) {
      chosen = m; tip.hidden = true; panel.textContent = ''; const head = el('p', 'head'), total = m.list.reduce((n, e) => n + e.n, 0);
      head.append(el('i', `key ${m.who}`), el('b', '', w(m.k) + (m.k === 'left' ? '' : ', ' + w(m.who))), time(span(m)), el('span', '', m.k === 'left' ? running(m.list) : `${filter(m.k)}. ${m.list.length > 1 ? things(m.list.length) + (AR ? '، ' : ', ') : ''}${many(total)}${m.no ? (AR ? '، ' : ', ') + w('refused') + (m.list.length > 1 ? ': ' + num(m.no) : '') : ''}`)); panel.append(head);
      const same = new Map(); for (const e of m.list) { const key = m.k === 'left' ? e.a : `${e.w}|${e.no || ''}|${e.did || ''}`, o = same.get(key); if (o) { o.n += e.n; o.b = Math.max(o.b, e.b) } else same.set(key, { ...e }) }
      const list = el('ul'); [...same.values()].slice(0, 40).forEach(e => { const li = el('li'), name = el('bdi', 'name', m.k === 'left' ? running([e]) : word(e)); name.dir = 'auto'; li.append(time(when(e.a)), name, el('span', '', m.k === 'left' ? '' : many(e.n) + (e.did ? (AR ? '، ' : ', ') + w(e.did === 'move' ? 'moved' : 'changed') : ''))); if (e.no) li.append(el('em', 'no', w('refused'))); list.append(li) });
      panel.append(list); if (same.size > 40) panel.append(el('p', 'small', `${num(same.size - 40)} ${w('more')}`));
      finish(m.last > m.a && to - from > CLOSEST * 1.01 ? button(w('here'), '', () => { const s = Math.max(CLOSEST, (m.last - m.a) * 1.25); panel.hidden = true; chosen = null; go(...inside((m.a + m.last - s) / 2, (m.a + m.last + s) / 2)); box.focus({ preventScroll: true }) }) : null) }
    function showStep(s) { chosen = null; panel.textContent = ''; const p = el('p', 'head'); p.append(el('i', `key ${s.who === 'agent' ? 'agent' : 'us'}`), el('b', '', `${w('step')} ${s.i + 1}`), time(when(s.a) + (s.b ? ` – ${when(s.b)}` : ''))); if (s.about) p.insertBefore(el('span', '', w('about')), p.lastChild); panel.append(p, el('p', '', s.text)); finish(null) }
    const press = (x, y) => { const b = badge(x, y); if (b) { if (b.s === b.to) { step = b.s; pick.value = b.s; showStep(steps[b.s]) } else { const s = (b.end - b.a) * 1.3; go(...inside(b.a - s * .1, b.a + s)) } return } const m = find(x, y); if (m) show(m); else if (chosen) { chosen = null; panel.hidden = true; paint() } };

    const held = new Map(); let moved = false, grip = null; const spot = e => { const r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top] };
    const hold = () => { const p = [...held.values()]; grip = p.length > 1 ? { t: at((p[0][0] + p[1][0]) / 2), d: Math.max(20, Math.abs(p[0][0] - p[1][0])), span: to - from } : p.length ? { t: at(p[0][0]), d: 0, x: p[0][0] } : null };
    canvas.onpointerdown = e => { if (e.button) return; cancelAnimationFrame(run); held.set(e.pointerId, spot(e)); moved = held.size > 1; hold(); tip.hidden = true };
    canvas.onpointermove = e => { const p = spot(e); if (!held.has(e.pointerId)) { if (e.pointerType === 'mouse') { const m = find(...p); canvas.style.cursor = m || badge(...p) ? 'pointer' : 'grab'; if (m !== hover) { hover = m; showTip(...p, m); paint() } } return }
      held.set(e.pointerId, p); const all = [...held.values()];
      if (all.length > 1) { moved = true; const mid = (all[0][0] + all[1][0]) / 2, d = Math.max(20, Math.abs(all[0][0] - all[1][0])), s = clamp(grip.span * grip.d / d, CLOSEST, FULL[1] - FULL[0]), a = grip.t - s * (mid - x0) / (x1 - x0); set(...inside(a, a + s)) }
      else if (moved || Math.abs(p[0] - grip.x) > 5) { if (!moved) { moved = true; try { canvas.setPointerCapture(e.pointerId) } catch { } canvas.style.cursor = 'grabbing' } const s = to - from, a = grip.t - s * (p[0] - x0) / (x1 - x0); set(...inside(a, a + s)) } };
    const let_go = (e, tap) => { if (!held.delete(e.pointerId)) return; if (!held.size) { if (tap && !moved) press(...spot(e)); canvas.style.cursor = 'grab' } else hold() };
    canvas.onpointerup = e => let_go(e, true); canvas.onpointercancel = e => let_go(e, false); canvas.onpointerleave = e => { if (held.has(e.pointerId) && !moved) let_go(e, false); hover = null; tip.hidden = true; paint() };
    canvas.ondblclick = e => zoom(2.5, spot(e)[0]);
    // the wheel scrolls the page until the timeline was clicked; a pinch on a touchpad always zooms
    box.addEventListener('wheel', e => { const sideways = e.shiftKey ? e.deltaY : Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : 0, unit = e.deltaMode ? 16 : 1;
      if (sideways) { e.preventDefault(); const s = to - from, d = sideways * unit / (x1 - x0) * s; return set(...inside(from + d, to + d)) }
      if (!e.ctrlKey && document.activeElement !== box) return; if (e.deltaY > 0 && to - from >= (FULL[1] - FULL[0]) * .999 && !e.ctrlKey) return;
      e.preventDefault(); cancelAnimationFrame(run); set(...inside(...around(Math.exp(-e.deltaY * unit * (e.ctrlKey ? .01 : .0022)), clamp(spot(e)[0], x0, x1)))) }, { passive: false });
    box.onpointerdown = () => box.focus({ preventScroll: true });
    const next = d => { const seen = marks.filter(m => m.box && m.a >= from && m.a <= to).sort((p, q) => p.y - q.y || p.a - q.a); if (!seen.length) return; const i = chosen ? seen.findIndex(m => m.k === chosen.k && m.who === chosen.who && m.a === chosen.a) : -1; show(seen[i < 0 ? d > 0 ? 0 : seen.length - 1 : (i + d + seen.length) % seen.length]) };
    box.onkeydown = e => { if (e.ctrlKey || e.altKey || e.metaKey) return; const act = { ArrowLeft: () => shift(-.2), ArrowRight: () => shift(.2), '+': () => zoom(2), '=': () => zoom(2), '-': () => zoom(.5), _: () => zoom(.5), 0: () => go(...FULL), Home: () => go(...FULL), n: () => next(1), N: () => next(1), p: () => next(-1), P: () => next(-1), Escape: () => { chosen = null; panel.hidden = true; paint() } }[e.key]; if (act) { e.preventDefault(); act() } };

    // the same as a table: between two steps, what was asked for
    const more = root.parentNode.querySelector(`details[data-table="${root.dataset.app}"]`);
    if (more) { more.hidden = false; const fill = () => { if (more.querySelector('table')) return; const t = el('table'), h = el('thead'), tr = el('tr'), body = el('tbody');
      for (const k of [['Step', 'الخطوة'], ['Kind', 'النوع'], ['What was asked for', 'ماذا طُلب']]) { const th = el('th', '', k[L]); th.scope = 'col'; tr.append(th) } h.append(tr); t.append(h, body);
      const parts = [{ i: -1, a: FULL[0], text: w('start') }, ...steps]; parts.forEach((s, j) => { const end = j + 1 < parts.length ? parts[j + 1].a : Infinity, own = events.filter(e => e.a >= s.a && e.a < end), groups = new Map(); if (!own.length && s.i < 0) return;
        for (const e of own) { const key = e.k + e.who; if (!groups.has(key)) groups.set(key, []); groups.get(key).push(e) }
        const order = GROUPS.flatMap(g => g[1]), sorted = [...groups.values()].sort((p, q) => order.indexOf(p[0].k) - order.indexOf(q[0].k) || (p[0].who > q[0].who ? -1 : 1)), label = () => { const td = el('th', ''); td.scope = 'rowgroup'; td.append(time(when(s.a < first ? first : s.a)), ` ${s.i < 0 ? '' : s.i + 1 + '. '}${s.text}`); return td };
        if (!sorted.length) { const r = el('tr'), td = el('td', '', w('nothing')); td.colSpan = 2; r.append(label(), td); body.append(r); return }
        sorted.forEach((g, n) => { const r = el('tr'), names = new Map(); if (!n) { const td = label(); td.rowSpan = sorted.length; r.append(td) } let all = 0, no = 0; for (const e of g) { all += e.n; if (e.no) no += e.n; names.set(word(e), (names.get(word(e)) || 0) + e.n) }
          if (g[0].k === 'left') { r.append(el('td', '', w('left')), el('td', '', running(g) + ': ' + g.map(e => e.w).join(', '))); body.append(r); return }
          const td = el('td'); td.append(`${many(all)}${no ? (AR ? '، ' : ', ') + w('refused') + ': ' + num(no) : ''}: `); const top = [...names].sort((p, q) => q[1] - p[1]); top.slice(0, 8).forEach(([x], q) => { const b = el('bdi', '', x); td.append(q ? (AR ? '، ' : ', ') : '', b) }); if (top.length > 8) td.append(AR ? ` و${num(top.length - 8)} غيرها` : ` and ${num(top.length - 8)} more`);
          r.append(el('td', '', `${w(g[0].k)}, ${w(g[0].who)}`), td); body.append(r) }) }); more.append(t) };
      more.addEventListener('toggle', () => { if (more.open) fill() }); if (more.open) fill() }

    new ResizeObserver(() => { if (box.clientWidth) { layout(); forZoom = 0; draw() } }).observe(box);
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => { layout(); forZoom = 0; draw() }) }

  let moved = false; for (const e of ['wheel', 'touchmove', 'keydown', 'pointerdown']) addEventListener(e, () => { moved = true }, { passive: true });
  addEventListener('hashchange', () => { moved = false });   // a click in the menu while the page still loads
  fetch('report.json').then(r => r.ok ? r.json() : Promise.reject(r.status)).then(d => {
    for (const root of places) { const app = d.apps[root.dataset.app]; if (!app) { root.closest('section, .asked')?.setAttribute('hidden', ''); continue } if (d['made-up']) root.before(el('p', 'made-up', w('made'))); timeline(root, app, d.facts || {}) }
    for (const e of document.querySelectorAll('[data-asked]')) { const a = d.apps[e.dataset.asked]; if (a) { e.hidden = false; for (const n of e.querySelectorAll('[data-n]')) n.textContent = num(a[n.dataset.n] || 0) } }
    // the pictures push the page down, so a link to a section is followed again, unless the reader has moved on
    const aim = location.hash.length > 1 && document.getElementById(location.hash.slice(1)); if (aim && !moved) requestAnimationFrame(() => requestAnimationFrame(() => aim.scrollIntoView({ behavior: 'instant' })));
  }).catch(() => places.forEach(p => { p.textContent = w('fail'); p.classList.add('failed') }));
})();
