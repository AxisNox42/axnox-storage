// AxNox 가이드 — 처음 실행 둘러보기 + 사용 방법. 모든 앱 공용 (원본: 10_AxnoxSeries/tools/guide/guide.js).
// 내용은 앱의 guide-data.js 가 window.AXNOX_GUIDE 로 넣습니다:
//   { app: 'craft', version: 1,
//     tour: [{ img: 'guide/tour-1.webp', title: '…', text: '…(HTML 가능)' }, …],
//     help: [{ id: 'install', title: '앱 설치', items: [{ title: '…', text: '…', img: 'guide/x.webp' }, …] }, …] }
// 처음 실행(또는 version 이 오르면) 둘러보기를 한 번 띄웁니다. ?noguide=1 이면 띄우지 않습니다.
// [data-guide="tour"] · [data-guide="help"] · [data-guide="help:<id>"] 를 누르거나 F1 → 열기. window.AxGuide 로도 엽니다.
(() => {
  const G = window.AXNOX_GUIDE;
  if (!G) return;
  const KEY = 'axnox.guide.' + G.app;
  const tour = G.tour || [];
  const help = G.help || [];
  let open = null; // { root, onClose, keys }

  const h = (tag, cls, html) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (html != null) e.innerHTML = html;
    return e;
  };
  const icon = {
    x: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>',
    left: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M10 3.5L5.5 8 10 12.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    right: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3.5L10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>',
  };

  function figure(src, alt) {
    const f = h('figure', 'axg-fig');
    if (!src) { f.classList.add('empty'); return f; }
    const img = h('img');
    img.src = src;
    img.alt = alt || '';
    img.loading = 'lazy';
    img.decoding = 'async';
    img.onerror = () => { f.classList.add('empty'); img.remove(); };
    f.append(img);
    return f;
  }

  function close() {
    if (!open) return;
    const o = open;
    open = null;
    window.removeEventListener('keydown', o.keys, true);
    o.root.classList.add('leaving');
    setTimeout(() => o.root.remove(), 160);
    o.onClose && o.onClose();
    if (o.prev && o.prev.focus) o.prev.focus();
  }

  function shell(kind, label, onClose) {
    if (open) close();
    const root = h('div', 'axg-scrim');
    const panel = h('div', 'axg-panel axg-' + kind);
    panel.setAttribute('role', 'dialog');
    panel.setAttribute('aria-modal', 'true');
    panel.setAttribute('aria-label', label);
    root.append(panel);
    root.addEventListener('mousedown', (e) => { if (e.target === root) close(); });
    document.body.append(root);
    const o = { root, onClose, prev: document.activeElement, keys: null };
    o.keys = (e) => {
      e.stopPropagation(); // 열린 동안 앱의 단축키(스페이스·방향키 등)로 새지 않게. 버튼 기본 동작은 그대로
      if (e.key === 'Escape') { e.preventDefault(); close(); return; }
      if (e.key === 'Tab') { // 대화 상자 안에서만 돌기
        const f = [...panel.querySelectorAll('button, [href], input, [tabindex]:not([tabindex="-1"])')].filter((x) => !x.disabled && x.offsetParent);
        if (!f.length) return;
        const i = f.indexOf(document.activeElement);
        if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
        else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); }
      }
      o.onKey && o.onKey(e);
    };
    window.addEventListener('keydown', o.keys, true); // 창 캡처 단계: 앱 단축키보다 먼저
    open = o;
    return { panel, o };
  }

  function markSeen() {
    try { localStorage.setItem(KEY, String(G.version || 1)); } catch {}
  }

  function openTour(start = 0) {
    if (!tour.length) return openHelp();
    const { panel, o } = shell('tour', (G.name || 'AxNox') + ' 둘러보기', markSeen);
    let i = Math.max(0, Math.min(start, tour.length - 1));

    const skip = h('button', 'axg-x', icon.x);
    skip.title = '닫기';
    skip.setAttribute('aria-label', '둘러보기 닫기');
    skip.onclick = close;
    const stage = h('div', 'axg-stage');
    const body = h('div', 'axg-body');
    const count = h('span', 'axg-count num');
    const title = h('h2', 'axg-title');
    const text = h('div', 'axg-text');
    body.append(count, title, text);
    const foot = h('div', 'axg-foot');
    const dots = h('div', 'axg-dots');
    dots.setAttribute('role', 'tablist');
    const later = h('button', 'axg-btn ghost', '건너뛰기');
    const prev = h('button', 'axg-btn ghost', icon.left + '<span>이전</span>');
    const next = h('button', 'axg-btn primary');
    later.onclick = close;
    prev.onclick = () => go(i - 1);
    next.onclick = () => (i === tour.length - 1 ? close() : go(i + 1));
    const right = h('div', 'axg-actions');
    right.append(prev, next);
    foot.append(later, dots, right);
    panel.append(skip, stage, body, foot);

    tour.forEach((s, k) => {
      const d = h('button', 'axg-dot');
      d.setAttribute('role', 'tab');
      d.setAttribute('aria-label', (k + 1) + '번째: ' + s.title);
      d.onclick = () => go(k);
      dots.append(d);
    });

    function go(k) {
      if (k < 0 || k >= tour.length) return;
      const back = k < i;
      i = k;
      const s = tour[i];
      stage.replaceChildren(figure(s.img, s.title));
      stage.dataset.dir = back ? 'back' : 'fwd';
      stage.classList.remove('swap'); void stage.offsetWidth; stage.classList.add('swap');
      count.textContent = (i + 1) + ' / ' + tour.length;
      title.textContent = s.title;
      text.innerHTML = s.text || '';
      [...dots.children].forEach((d, n) => d.setAttribute('aria-selected', String(n === i)));
      prev.hidden = i === 0;
      later.hidden = i === tour.length - 1;
      next.innerHTML = i === tour.length - 1 ? '<span>시작하기</span>' : '<span>다음</span>' + icon.right;
      next.focus();
    }
    o.onKey = (e) => {
      if (e.target && /INPUT|TEXTAREA/.test(e.target.tagName)) return;
      if (e.key === 'ArrowRight') { e.preventDefault(); go(i + 1); }
      if (e.key === 'ArrowLeft') { e.preventDefault(); go(i - 1); }
    };
    go(i);
  }

  function openHelp(id) {
    if (!help.length) return openTour();
    const { panel } = shell('help', (G.name || 'AxNox') + ' 사용 방법');
    const head = h('div', 'axg-hhead');
    const ht = h('h2', 'axg-htitle', '사용 방법');
    const again = h('button', 'axg-btn ghost sm', '둘러보기 다시 보기');
    again.onclick = () => openTour(0);
    const x = h('button', 'axg-x', icon.x);
    x.title = '닫기';
    x.setAttribute('aria-label', '사용 방법 닫기');
    x.onclick = close;
    head.append(ht, tour.length ? again : h('span'), x);
    const nav = h('nav', 'axg-nav');
    nav.setAttribute('aria-label', '주제');
    const main = h('div', 'axg-main');
    const wrap = h('div', 'axg-hbody');
    wrap.append(nav, main);
    panel.append(head, wrap);

    help.forEach((t, k) => {
      const b = h('button', 'axg-topic');
      b.textContent = t.title;
      b.onclick = () => show(k);
      nav.append(b);
    });

    function show(k) {
      const t = help[k];
      [...nav.children].forEach((b, n) => b.setAttribute('aria-current', String(n === k)));
      main.replaceChildren();
      main.scrollTop = 0;
      main.append(h('h3', 'axg-ttitle', t.title));
      if (t.lead) main.append(h('p', 'axg-lead', t.lead));
      for (const it of t.items || []) {
        const sec = h('section', 'axg-item');
        if (it.title) sec.append(h('h4', null, it.title));
        if (it.text) sec.append(h('div', 'axg-itext', it.text));
        if (it.img) sec.append(figure(it.img, it.title));
        main.append(sec);
      }
    }
    const k = Math.max(0, help.findIndex((t) => t.id === id));
    show(k);
    nav.children[k].focus();
  }

  document.addEventListener('click', (e) => {
    const b = e.target.closest && e.target.closest('[data-guide]');
    if (!b) return;
    const v = b.getAttribute('data-guide');
    e.preventDefault();
    if (v === 'tour') openTour(0);
    else openHelp(v.startsWith('help:') ? v.slice(5) : undefined);
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'F1' && !open && !e.defaultPrevented) { e.preventDefault(); openHelp(); }
  });

  window.AxGuide = { openTour, openHelp, close, reset: () => { try { localStorage.removeItem(KEY); } catch {} } };

  // 처음이면 둘러보기
  const q = new URLSearchParams(location.search);
  let seen = null;
  try { seen = localStorage.getItem(KEY); } catch {}
  if (!q.has('noguide') && tour.length && seen !== String(G.version || 1)) {
    const go = () => setTimeout(() => { if (!open) openTour(0); }, G.delay ?? 600);
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', go);
    else go();
  }
})();
