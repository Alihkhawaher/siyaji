/* The film. draw(n, t) sets chapter n at t seconds and nothing else, so pause, replay, a jump and a picture of one moment need nothing more.
   It plays when it comes into view and rests at the end; with reduced motion it waits for the play button. For a picture: #film=2:3.5 */
(() => {
  const film = document.getElementById('film'), $ = s => film.querySelector(s), stage = $('.stage'), world = $('.world');
  const clamp = v => Math.min(1, Math.max(0, v)), out = v => 1 - (1 - v) ** 3, soft = v => v < .5 ? 4 * v ** 3 : 1 - (2 - 2 * v) ** 3 / 2;
  const at = (t, from, long = .6, how = out) => how(clamp((t - from) / long)), mix = (a, b, p) => a + (b - a) * p;
  const NS = 'http://www.w3.org/2000/svg', svg = (p, n, a) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); return p.appendChild(e) };

  // the film's words in Arabic (ar.html); a word that is missing here stays English
  const AR = document.documentElement.lang === 'ar', WORDS = {
    'Today': 'اليوم', 'An AI app runs as you.': 'تطبيق الذكاء الاصطناعي يعمل باسمك.', 'So it can open everything that you can: documents, photos, keys, other programs\' data.': 'لذلك يستطيع فتح كل ما تستطيع أنت فتحه: المستندات والصور والمفاتيح وبيانات البرامج الأخرى.',
    'The fence': 'السياج', 'Siyaji puts a fence around it.': 'يضع «سياجي» سياجًا حوله.', 'The app gets its own folders, Windows\' folders and the project you choose. Everything else is closed.': 'يحصل التطبيق على مجلداته ومجلدات ويندوز والمشروع الذي تختاره. وكل ما عدا ذلك مغلق.',
    'Refused': 'رُفض', 'It asks. It is told no.': 'يطلب، فيُقال له: لا.', 'Nothing is faked: the app gets "access denied", and the log gets a line.': 'لا شيء مزوّر: يتلقى التطبيق «تم رفض الوصول»، ويُضاف سطر إلى السجل.',
    'You choose': 'أنت تختار', 'An app doesn\'t start? Watch what it needs.': 'التطبيق لا يبدأ؟ راقب ما يحتاجه.', 'Monitor mode lets it work and shows what it asked for. Then you decide.': 'وضع المراقبة يتركه يعمل، ويبيّن ما طلبه. ثم تقرر أنت.',
    'Addresses': 'العناوين', 'Where does it connect?': 'بماذا يتصل؟', 'You choose the addresses too. One can look like the maker\'s and lead to another company: Siyaji tells you.': 'العناوين أيضًا تختارها أنت. وقد يبدو أحدها تابعًا للشركة المصنّعة ويؤدي إلى شركة أخرى، فيخبرك «سياجي».',
    'Done': 'النهاية', 'Your AI app works. Your files stay yours.': 'تطبيقك يعمل. وملفاتك تبقى لك.', 'It reduces the risk. It is not full protection.': 'يقلّل الخطر، وليس حماية كاملة.',
    'Your project': 'مشروعك', 'you chose this': 'أنت اخترته', 'Its own folder': 'مجلده الخاص', 'settings, sign-in': 'الإعدادات والدخول', 'Documents': 'المستندات', 'contracts, taxes': 'عقود وضرائب', 'Photos': 'الصور', 'family': 'العائلة',
    'SSH keys': 'مفاتيح SSH', 'doors to your servers': 'أبواب خوادمك', 'Browser data': 'بيانات المتصفح', 'history, sign-ins': 'السجل والدخول', 'Other drives': 'أقراص أخرى', 'backups, clients': 'نسخ وعملاء',
    'The app asked for your Documents': 'طلب التطبيق مستنداتك', 'The app asked for your SSH keys': 'طلب التطبيق مفاتيح SSH', 'The app asked for Chrome\'s data': 'طلب التطبيق بيانات Chrome',
    'Allow changes': 'اسمح بالتغيير', 'Leave closed': 'اتركه مغلقًا', 'Never': 'مغلق دائمًا', 'Choose': 'اختر', 'on your list': 'في قائمتك', 'looks like the maker\'s': 'يبدو تابعًا للشركة المصنّعة', 'where it really leads: another company': 'وجهته الحقيقية: شركة أخرى',
    'I changed the three prices on your page.': 'غيّرت الأسعار الثلاثة في صفحتك.', 'Play': 'تشغيل', 'Pause': 'إيقاف مؤقت', 'Play again': 'تشغيل من جديد' };
  const w = s => AR && WORDS[s] || s;

  const CHAPTERS = [
    ['Today', 7.5, 'An AI app runs as you.', 'So it can open everything that you can: documents, photos, keys, other programs\' data.'],
    ['The fence', 7, 'Siyaji puts a fence around it.', 'The app gets its own folders, Windows\' folders and the project you choose. Everything else is closed.'],
    ['Refused', 8.5, 'It asks. It is told no.', 'Nothing is faked: the app gets "access denied", and the log gets a line.'],
    ['You choose', 8, 'An app doesn\'t start? Watch what it needs.', 'Monitor mode lets it work and shows what it asked for. Then you decide.'],
    ['Addresses', 8.5, 'Where does it connect?', 'You choose the addresses too. One can look like the maker\'s and lead to another company: Siyaji tells you.'],
    ['Done', 6, 'Your AI app works. Your files stay yours.', 'It reduces the risk. It is not full protection.']].map(([c, long, b, s]) => [w(c), long, w(b), w(s)]);
  const END = CHAPTERS.length - 1;

  const I = { doc: 'M4 1.5H9.5L13 5V14.5H4ZM9.5 1.5V5H13', pic: 'M2 3H14V13H2ZM2 11L6 7.5L9 10.500L11 8.5L14 11', key: 'M9.3 6.7A3.300 3.300 0 1 0 6.700 9.300L8 8M8 8L14 14M12 12L13.500 10.500', web: 'M8 1.700A6.300 6.300 0 1 0 8 14.300A6.300 6.300 0 1 0 8 1.700M1.700 8H14.300M8 1.700C5 5 5 11 8 14.300C11 11 11 5 8 1.700', code: 'M5.500 4L1.500 8L5.500 12M10.500 4L14.500 8L10.500 12', box: 'M2 5L8 2L14 5V11L8 14L2 11ZM2 5L8 8L14 5M8 8V14' };
  // name, second line, picture, allowed, place (computer), place (phone)
  const FILES = [
    ['Your project', 'you chose this', 'code', 1, [70, 200], [4, 330]], ['Its own folder', 'settings, sign-in', 'box', 1, [70, 470], [4, 400]],
    ['Documents', 'contracts, taxes', 'doc', 0, [826, 176], [204, 330]], ['Photos', 'family', 'pic', 0, [872, 256], [4, 470]],
    ['SSH keys', 'doors to your servers', 'key', 0, [884, 336], [204, 400]], ['Browser data', 'history, sign-ins', 'web', 0, [872, 416], [204, 470]], ['Other drives', 'backups, clients', 'box', 0, [826, 496], [4, 540]]];
  const box = $('.files'), files = FILES.map(([n, s, i, ok]) => {
    const e = document.createElement('div'); e.className = 'file' + (ok ? ' yes' : '');
    e.innerHTML = `<svg class="sign" viewBox="0 0 16 16"><path d="${I[i]}"/></svg><span>${w(n)}<small>${w(s)}</small></span><u class="ring"></u><svg class="sign mark" viewBox="0 0 16 16"><path d="${ok ? 'M2.500 8.500L6.300 12.300L13.500 4' : 'M3 8H13'}"/></svg>`;
    return box.appendChild(e) });
  const rays = $('.rays'), ray = files.map(() => [svg(rays, 'line', {}), svg(rays, 'circle', { r: 5 })]);
  const LOG = [['Claude asked for your Documents', 2.300], ['Claude asked for your SSH keys', 3.500], ['Claude asked for Chrome\'s data', 4.700]];
  const logs = LOG.map(([s]) => { const l = document.createElement('li'); l.innerHTML = `<span>${w(s.replace('Claude', 'The app'))}</span><i>${w('Refused')}</i>`; return $('.log ol').appendChild(l) });
  const PICK = [['Your project', 'Allow changes', 2.600, 'on'], ['Its own folder', 'Allow changes', 3.400, 'on'], ['Browser data', 'Leave closed', 4.200, ''], ['SSH keys', 'Never', 5, 'never']];
  const picks = PICK.map(([s]) => { const l = document.createElement('li'); l.innerHTML = `<span>${w(s)}</span><i>${w('Choose')}</i>`; return $('.choose ul').appendChild(l) });
  const hosts = ['.host.a', '.host.b', '.host.c'].map(s => $(s)), wires = [0, 1, 2].map(() => svg($('.wire'), 'path', { pathLength: 1, 'stroke-dasharray': 1 }));
  hosts[0].innerHTML = `<bdi>api.openai.com</bdi><small>${w('on your list')}</small>`; hosts[1].innerHTML = `<bdi>s-cdn.anthropic.com</bdi><small>${w('looks like the maker\'s')}</small>`; hosts[2].innerHTML = `<bdi>b-0.hexagon-cdn.com</bdi><small>${w('where it really leads: another company')}</small>`;
  const says = CHAPTERS.map(([, , b, s]) => { const e = document.createElement('div'); e.innerHTML = '<b></b><span></span>'; e.children[0].textContent = b; e.children[1].textContent = s; return $('.says').appendChild(e) });
  const app = $('.app'), fence = $('.fence'), rect = $('.fence rect'), tag = $('.fence em'), log = $('.log'), choose = $('.choose'), typed = $('.app .it span');
  rect.setAttribute('pathLength', 100); rect.style.strokeDasharray = 100;

  const DONE = w('I changed the three prices on your page.');

  let W = 0, H = 0, k = 1, phone = false, stars = [];
  const sky = $('.sky'), g = sky.getContext('2d');
  const put = (e, x, y, o = 1, s = 1) => { e.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px) scale(${s.toFixed(3)})`; e.style.opacity = o.toFixed(3); e.style.visibility = o < .004 ? 'hidden' : 'visible' };
  const size = () => {
    const r = stage.getBoundingClientRect(), d = Math.min(2, devicePixelRatio || 1); W = r.width; H = r.height; phone = W < 700;
    sky.width = W * d; sky.height = H * d; g.setTransform(d, 0, 0, d, 0, 0);
    const w = phone ? 400 : 1100, h = phone ? 620 : 640; k = Math.min(W / w, H / h); world.style.width = w + 'px'; world.style.height = h + 'px';
    world.style.left = (W - w * k) / 2 + 'px'; world.style.top = (H - h * k) / 2 + 'px'; world.style.transform = `scale(${k})`;
    let s = 7; const rnd = () => (s = s * 16807 % 2147483647) / 2147483647; stars = Array.from({ length: 70 }, () => [rnd(), rnd(), .4 + rnd() * 1.1, rnd() * 6.300]) };

  function draw(n, t) {
    const LONG = CHAPTERS[n][1], all = CHAPTERS.slice(0, n).reduce((a, c) => a + c[1], 0) + t;
    // the words
    says.forEach((e, i) => { const o = i === n ? at(t, .1, .5) * (n === END ? 1 : 1 - at(t, LONG - .4, .4)) : 0; e.style.opacity = o; e.style.transform = `translateY(${(1 - o) * 10}px)` });
    // where the app stands in each chapter
    const home = phone ? [[104, 160], [104, 160], [104, 160], [113, 170], [113, 292], [104, 160]] : [[405, 236], [405, 236], [405, 196], [150, 236], [60, 270], [405, 236]];
    const scale = phone ? [.66, .66, .66, .6, .6, .66] : [1, 1, 1, 1, .9, 1];
    const p = at(t, 0, .9, soft), a = home[Math.max(0, n - 1)], b = home[n], x = mix(a[0], b[0], p), y = mix(a[1], b[1], p), z = mix(scale[Math.max(0, n - 1)], scale[n], p);
    const arrive = n ? 1 : at(t, .3, .8); app.style.transformOrigin = fence.style.transformOrigin = '0 0';
    put(app, x, y + (1 - arrive) * 30, arrive, z); typed.textContent = DONE.slice(0, n ? 99 : Math.round(at(t, 1.600, 1.600, v => v) * DONE.length));
    const up = n === 0 ? 0 : n === 1 ? at(t, .9, 1.500, soft) : 1; put(fence, x - 20 * z, y - 20 * z, up ? 1 : 0, z); rect.style.strokeDashoffset = 100 * (1 - up); tag.style.opacity = at(up, .7, .3);
    const cx = x + 145 * z, cy = y + 107 * z;

    // the files around it, and what it asks for
    const show0 = [1, 1, 1, 0, 0, 1][n], was0 = n ? [1, 1, 1, 0, 0, 1][n - 1] : 0, ask = [0, 0, 1.300, 1.700, 2.900, 4.100, 5.300];
    files.forEach((e, i) => {
      const hide = phone && n === 2 && [3, 5, 6].includes(i), show = hide ? 0 : show0, was = phone && n === 3 && [3, 5, 6].includes(i) ? 0 : was0, ok = FILES[i][3], [fx, fy] = FILES[i][phone ? 5 : 4], o = n === 0 ? at(t, .7 + i * .13, .5) : mix(was, show, at(t, show > was ? .3 + i * .06 : 0, .45));
      const reach = n === 0 ? at(t, 2.600 + i * .42, .5) : n === 1 ? 1 - at(t, .6, .5) : n === 2 && !ok ? at(t, ask[i], .35, v => v) * (1 - at(t, ask[i] + .95, .3)) : n === END && ok ? at(t, 1 + i * .25, .6) : n === 2 && ok ? at(t, .5, .5) : 0;
      const calm = n === 1 ? at(t, 1.900 + i * .09, .4) : n >= 2 ? 1 : 0, dim = ok || n === 0 ? 1 : n === 2 ? 1 : mix(1, .62, calm);
      put(e, fx, fy, o * dim, phone ? .96 : 1);
      e.querySelector('.mark').style.opacity = calm; e.querySelector('.mark').style.transform = `scale(${mix(.4, 1, calm)})`; e.querySelector('.ring').style.opacity = n === 0 ? reach * .9 : 0;
      // a line from the app to the file; behind the fence it ends there when the file is closed
      const [l, c] = ray[i], tx = fx + (fx > cx ? 0 : 196), ty = fy + 28, open = n === 0 || n === 1 || ok; let ex = mix(cx, tx, reach), ey = mix(cy, ty, reach);
      if (!open) { const hw = 165 * z, hh = 127 * z, dx = tx - cx, dy = ty - cy, q = Math.min(hw / Math.abs(dx || 1), hh / Math.abs(dy || 1)); ex = mix(cx, cx + dx * q, reach); ey = mix(cy, cy + dy * q, reach) }
      const vis = reach > .01 && o > .05 ? Math.min(1, o) : 0, col = n === 0 || n === 1 && !ok ? '#F2C873' : ok ? '#95D5A0' : '#C6D1D7';
      for (const [q, v] of [['x1', cx], ['y1', cy], ['x2', ex], ['y2', ey], ['stroke', col], ['opacity', vis * .85]]) l.setAttribute(q, v);
      for (const [q, v] of [['cx', ex], ['cy', ey], ['fill', col], ['opacity', vis]]) c.setAttribute(q, v) });

    // the log
    const lo = n === 2 ? at(t, .9, .6) * (1 - at(t, LONG - .5, .4)) : 0; { const s = phone ? .86 : .8; put(log, phone ? 31 : 393, (phone ? 466 : 458) + (1 - lo) * 24, lo, s) }
    logs.forEach((e, i) => { const q = n === 2 ? at(t, [2, 3.200, 4.400][i], .4) : 0; e.style.opacity = q; e.style.transform = `translateX(${(1 - q) * -14}px)` });

    // you choose
    const co = n === 3 ? at(t, .8, .6) * (1 - at(t, LONG - .5, .4)) : 0; put(choose, phone ? 10 : 560, (phone ? 345 : 226) + (1 - co) * 24, co, phone ? .97 : 1.120);
    picks.forEach((e, i) => { const q = co ? at(t, 1.300 + i * .18, .4) : 0, done = t > PICK[i][2] && n === 3; e.style.opacity = q; e.className = done ? PICK[i][3] : ''; e.lastChild.textContent = w(done ? PICK[i][1] : 'Choose'); e.lastChild.style.transform = `scale(${done ? 1 + .12 * (1 - at(t, PICK[i][2], .35)) : 1})` });

    // addresses
    const P = phone ? [[75, 158], [75, 464], [75, 552]] : [[470, 190], [470, 420], [810, 420]], on = [.9, 2.600, 4.600];
    hosts.forEach((e, i) => { const q = n === 4 ? at(t, on[i], .5) * (1 - at(t, LONG - .4, .35)) : 0; put(e, P[i][0], P[i][1] + (1 - q) * 14, q, 1); e.style.borderColor = i === 0 ? '#95D5A0' : i === 2 ? '#F2C873' : '#3A464D' });
    const line = phone ? [`M200 ${y - 12}L200 222`, `M200 ${y + 140}L200 464`, 'M200 528L200 552'] : [`M${x + 262} ${y + 60}C400 300 400 224 470 224`, `M${x + 262} ${y + 120}C400 400 400 454 470 454`, 'M720 454L810 454'];
    wires.forEach((e, i) => { const q = n === 4 ? at(t, on[i] - .3, .6, soft) : 0; e.setAttribute('d', line[i]); e.setAttribute('stroke-dashoffset', 1 - q); e.setAttribute('stroke', i === 0 ? '#95D5A0' : '#F2C873'); e.setAttribute('opacity', q ? 1 - at(t, LONG - .4, .35) : 0) });

    // the air behind
    g.clearRect(0, 0, W, H); const gx = (x + 145 * z) * k + (W - (phone ? 400 : 1100) * k) / 2, gy = cy * k + (H - (phone ? 620 : 640) * k) / 2, warm = n === 0 ? 1 : n === 1 ? 1 - at(t, 1, 1.400) : 0;
    const l = g.createRadialGradient(gx, gy, 10, gx, gy, Math.max(W, H) * .62); l.addColorStop(0, `rgba(${mix(40, 96, warm) | 0},${mix(104, 78, warm) | 0},${mix(112, 42, warm) | 0},.62)`); l.addColorStop(1, 'rgba(16,23,27,0)'); g.fillStyle = l; g.fillRect(0, 0, W, H);
    for (const [sx, sy, r, f] of stars) { g.globalAlpha = .18 + .16 * Math.sin(all * .9 + f); g.fillStyle = '#B1BEC5'; g.beginPath(); g.arc((sx * W + all * 3 * r) % W, sy * H, r, 0, 7); g.fill() } g.globalAlpha = 1 }

  // play, pause, jump
  const pp = $('.play'), name = $('.controls .name'), segs = CHAPTERS.map(([c], i) => { const b = document.createElement('button'); b.type = 'button'; b.setAttribute('aria-label', `${i + 1}. ${c}`); b.innerHTML = '<i></i>'; b.onclick = () => go(i); return $('.chapters').appendChild(b) });
  let now = 0, t = 0, running = false, then = 0, wanted = !matchMedia('(prefers-reduced-motion: reduce)').matches, ended = false, seen = false;
  const face = () => { pp.innerHTML = running ? '<svg viewBox="0 0 16 16"><path d="M3 2H6.500V14H3ZM9.500 2H13V14H9.500Z"/></svg>' : '<svg viewBox="0 0 16 16"><path d="M4 2L14 8L4 14Z"/></svg>'; pp.setAttribute('aria-label', w(running ? 'Pause' : ended ? 'Play again' : 'Play')) };
  const paint = () => { draw(now, t); segs.forEach((b, i) => { b.firstChild.style.setProperty('--p', i < now ? 1 : i === now ? clamp(t / CHAPTERS[i][1]) : 0); b.setAttribute('aria-current', i === now) }); name.textContent = CHAPTERS[now][0] };
  const tick = c => { if (!running) return; t += Math.min(.1, (c - then) / 1000); then = c;
    if (t >= CHAPTERS[now][1]) { if (now === END) { t = CHAPTERS[END][1]; running = false; ended = true; face(); paint(); return } now++; t = 0 } paint(); requestAnimationFrame(tick) };
  const run = on => { if (on === running) return; running = on; face(); if (on) { then = performance.now(); requestAnimationFrame(tick) } };
  const go = i => { now = i; t = 0; ended = false; wanted = true; paint(); run(true) };
  pp.onclick = () => { if (ended) return go(0); wanted = !running; run(wanted) };
  $('.controls').onkeydown = e => { const d = { ArrowRight: AR ? -1 : 1, ArrowLeft: AR ? 1 : -1 }[e.key]; if (d) { e.preventDefault(); go(Math.min(END, Math.max(0, now + d))); segs[now].focus() } };
  addEventListener('resize', () => { size(); paint() }); size();
  const one = location.hash.match(/^#film=(\d):([\d.]+)$/); face();
  if (one) { now = +one[1]; t = +one[2]; paint(); addEventListener('load', () => film.scrollIntoView({ behavior: 'instant' })); return }
  if (!wanted) t = 4.500; paint();
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (!ended) run(seen && wanted) }, { threshold: .35 }).observe(stage);
})();
