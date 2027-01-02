/* "See the app": the list of steps becomes a walk through, one large picture beside the steps (below them on a phone). Without this file all steps stand below each other.
   Steps are counted from the page, so a new <li> is a new step. Arrow keys follow the reading direction; a picture opens large in a <dialog>. */
(() => {
  const rtl = document.documentElement.dir === 'rtl', AR = document.documentElement.lang === 'ar', still = matchMedia('(prefers-reduced-motion: reduce)');
  const W = AR ? { prev: 'الخطوة السابقة', next: 'الخطوة التالية', of: (n, all) => `${n} من ${all}`, close: 'إغلاق', big: 'الصورة كبيرة' } : { prev: 'Step before', next: 'Next step', of: (n, all) => `${n} of ${all}`, close: 'Close', big: 'The picture, large' };
  const button = (text, name, act) => { const b = document.createElement('button'); b.type = 'button'; b.textContent = text; if (name) { b.setAttribute('aria-label', name); b.title = name } b.onclick = act; return b };
  for (const tour of document.querySelectorAll('.tour')) {
    const list = tour.querySelector('.steps'), steps = [...list.children], shots = steps.map(s => s.querySelector('.shot')), images = shots.map(s => s.querySelector('img')); let now = 0;
    const heads = steps.map((s, i) => { const h = s.querySelector('h3'), b = button('', '', () => show(i)); b.append(...h.childNodes); h.append(b); return b });
    const count = document.createElement('output'), back = button('‹', W.prev, () => show(now - 1)), on = button('›', W.next, () => show(now + 1)), bar = document.createElement('div'); if (rtl) { back.textContent = '›'; on.textContent = '‹' }
    bar.className = 'turn'; bar.append(back, count, on); list.after(bar);

    const big = document.createElement('dialog'), pan = document.createElement('div'), large = document.createElement('img'), tools = document.createElement('div'), says = document.createElement('b');
    big.className = 'big'; big.setAttribute('aria-label', W.big); pan.className = 'pan'; tools.className = 'turn'; pan.append(large);
    const back2 = button(back.textContent, W.prev, () => show(now - 1)), on2 = button(on.textContent, W.next, () => show(now + 1)); tools.append(back2, says, on2, button(W.close, '', () => big.close())); big.append(tools, pan); tour.append(big);

    const show = i => { if (i < 0 || i >= steps.length) return; now = i;
      steps.forEach((s, n) => { s.classList.toggle('now', n === i); heads[n].setAttribute('aria-expanded', n === i) });
      for (const n of [i, i + 1]) if (images[n]) images[n].loading = 'eager';   // the next one is there before it is asked for
      count.textContent = W.of(i + 1, steps.length); for (const b of [back, back2]) b.disabled = i === 0; for (const b of [on, on2]) b.disabled = i === steps.length - 1; if (big.open) fill() };
    const fill = () => { const i = images[now]; large.src = i.currentSrc || i.src; large.alt = i.alt; says.textContent = `${now + 1}. ${heads[now].lastChild.textContent}`; large.classList.toggle('tall', (i.naturalWidth || 2000) < 1600); pan.scrollTo(rtl ? pan.scrollWidth : 0, 0) };
    shots.forEach(s => { s.onclick = e => { if (e.ctrlKey || e.metaKey || e.shiftKey || !big.showModal) return; e.preventDefault(); big.showModal(); fill() } });
    big.onclick = e => { if (e.target === big || e.target === pan) big.close() };
    tour.onkeydown = e => { if (e.ctrlKey || e.altKey || e.metaKey) return; const d = { ArrowRight: rtl ? -1 : 1, ArrowLeft: rtl ? 1 : -1, ArrowDown: 1, ArrowUp: -1 }[e.key]; if (!d || big.open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) return; e.preventDefault(); const had = heads.includes(document.activeElement); show(Math.min(steps.length - 1, Math.max(0, now + d))); if (had) heads[now].focus({ preventScroll: true }) };
    // a swipe turns the page; a slow or slanted one is left to the browser
    let from = null; list.addEventListener('touchstart', e => { const t = e.touches[0]; from = e.touches.length === 1 && e.target.closest('.shot') ? [t.clientX, t.clientY] : null }, { passive: true });
    list.addEventListener('touchend', e => { if (!from) return; const t = e.changedTouches[0], x = t.clientX - from[0], y = t.clientY - from[1]; from = null; if (Math.abs(x) > 45 && Math.abs(x) > 1.6 * Math.abs(y)) { e.preventDefault(); show(now + (x < 0 === !rtl ? 1 : -1)) } });
    tour.classList.add('live'); show(0) }
})();
