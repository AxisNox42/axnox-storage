// UI only: shows what Rust decided and forwards input. No analysis logic here.
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

const st = {
  settings: null,
  volumes: [],
  report: null,
  history: [],
  busy: false,
  page: 'scope',
  open: {}, // method id -> show all items
};

const METHOD_IC = { cleanup: 'broom', dupes: 'copy', wof: 'compress', png: 'image' };

function size(b) {
  const u = ['B', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  let v = b;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return i === 0 ? `${b} B` : `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${u[i]}`;
}
const num = (n) => n.toLocaleString('ko-KR');
function errText(e) { return typeof e === 'string' ? e : (e && e.message) || String(e); }
function showError(e) { $('#errtext').textContent = errText(e); $('#errbar').hidden = false; }
let toastTimer;
function toast(msg, ms = 3200) {
  const t = $('#toast');
  t.textContent = msg;
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove('show'), ms);
}
function when(sec) {
  const d = new Date(sec * 1000);
  const p = (n) => String(n).padStart(2, '0');
  return `${d.getMonth() + 1}월 ${d.getDate()}일 ${p(d.getHours())}:${p(d.getMinutes())}`;
}

function confirmBox(title, text, yes) {
  return new Promise((res) => {
    $('#m-title').textContent = title;
    $('#m-text').textContent = text;
    $('#m-yes').textContent = yes;
    $('#modal').hidden = false;
    const done = (v) => { $('#modal').hidden = true; $('#m-yes').onclick = $('#m-no').onclick = null; res(v); };
    $('#m-yes').onclick = () => done(true);
    $('#m-no').onclick = () => done(false);
  });
}

/* ---------- pages ---------- */
function go(page) {
  st.page = page;
  document.querySelectorAll('.nav .tab').forEach((t) => t.classList.toggle('active', t.dataset.page === page));
  for (const p of ['scope', 'result', 'history']) $(`#page-${p}`).hidden = p !== page;
}

/* ---------- drives (sidebar) ---------- */
function renderDrives() {
  $('#drives').innerHTML = st.volumes.map((v) => {
    const used = v.total ? Math.round(((v.total - v.free) / v.total) * 100) : 0;
    return `<div class="drv" title="${esc(v.root)} · ${esc(v.fs)} · ${size(v.total)} 중 ${size(v.free)} 남음">
      <div class="d-top"><b>${esc(v.root.replace(/\\$/, ''))}</b><span class="d-free">${size(v.free)} 남음</span></div>
      <div class="bar"><i style="width:${used}%"></i></div></div>`;
  }).join('');
}

/* ---------- scope page ---------- */
async function saveSettings() {
  try {
    st.settings = await api.invoke('save_settings', { settings: st.settings });
  } catch (e) { showError(e); }
  renderScope();
}

function rowHtml(path, i, kind, on) {
  const toggle = kind === 'scope' ? `<button class="toggle ${on ? 'on' : ''}" data-act="toggle" data-i="${i}" role="switch" aria-checked="${on}" title="켜기/끄기"></button>` : '';
  return `<div class="row ${on === false ? 'off' : ''}">
    ${toggle}<span class="path" title="${esc(path)}">${esc(path)}</span>
    <button class="btn ghost sm icon" data-act="reveal" data-path="${esc(path)}" title="탐색기에서 열기">${ic('eye')}</button>
    <button class="btn ghost sm icon" data-act="remove-${kind}" data-i="${i}" title="빼기">${ic('x')}</button>
  </div>`;
}

function renderScope() {
  const s = st.settings;
  if (!s) return;
  $('#scopes').innerHTML = s.scopes.map((sc, i) => rowHtml(sc.path, i, 'scope', sc.on)).join('');
  $('#scopes-empty').hidden = s.scopes.length > 0;
  $('#excludes').innerHTML = s.excludes.map((p, i) => rowHtml(p, i, 'ex')).join('');
  $('#excludes-empty').hidden = s.excludes.length > 0;
  const have = new Set(s.scopes.map((x) => x.path.toLowerCase().replace(/\\$/, '')));
  $('#quick').innerHTML = st.volumes
    .filter((v) => !have.has(v.root.toLowerCase().replace(/\\$/, '')))
    .map((v) => `<button class="chip" data-act="add-drive" data-path="${esc(v.root)}">${ic('drive')}${esc(v.root)} 전체 추가 <span class="tag">${esc(v.fs)}</span></button>`)
    .join('');
  document.querySelectorAll('#methods .toggle').forEach((t) => {
    const on = !!s.methods[t.dataset.m];
    t.classList.toggle('on', on);
    t.setAttribute('aria-checked', on);
  });
  document.querySelectorAll('#cpu-seg button').forEach((b) => {
    const on = Number(b.dataset.cpu) === (s.cpu_limit || 50);
    b.classList.toggle('on', on);
    b.setAttribute('aria-checked', on);
  });
  const proj = s.protect_projects !== false;
  $('#proj-toggle').classList.toggle('on', proj);
  $('#proj-toggle').setAttribute('aria-checked', proj);
  const boost = !!s.boost;
  $('#boost-toggle').classList.toggle('on', boost);
  $('#boost-toggle').setAttribute('aria-checked', boost);
  $('#boost-row').classList.toggle('on', boost);
  if (document.activeElement !== $('#min-age')) $('#min-age').value = s.min_age_days;
  const any = s.scopes.some((x) => x.on) && Object.values(s.methods).some(Boolean);
  $('#btn-scan').disabled = st.busy || !any;
}

async function pickInto(list) {
  try {
    const p = await api.invoke('pick_folder');
    if (!p) return;
    if (list === 'scope') st.settings.scopes.push({ path: p, on: true });
    else st.settings.excludes.push(p);
    await saveSettings();
  } catch (e) { showError(e); }
}

/* ---------- work strip ---------- */
function setBusy(b, phase = '') {
  st.busy = b;
  $('#work').hidden = !b;
  if (b) {
    $('#w-phase').textContent = phase;
    $('#w-count').textContent = '';
    $('#w-cur').textContent = '';
    $('#w-bar').style.width = '';
    $('#w-bar').parentElement.classList.add('indet');
  }
  renderScope();
  renderResult();
  renderHistory();
}

function onProgress(p) {
  if (!st.busy) return;
  $('#w-phase').textContent = p.phase;
  const bits = [];
  if (p.files) bits.push(`파일 ${num(p.files)}개 · ${size(p.bytes)}`);
  if (p.total) bits.push(`${num(p.done)} / ${num(p.total)}`);
  $('#w-count').textContent = bits.join('  ·  ');
  $('#w-cur').textContent = p.current || '';
  const bar = $('#w-bar');
  if (p.total) {
    bar.parentElement.classList.remove('indet');
    bar.style.width = `${Math.min(100, (p.done / p.total) * 100)}%`;
  } else {
    bar.parentElement.classList.add('indet');
  }
}

async function startScan() {
  try {
    setBusy(true, '분석 준비 중');
    await api.invoke('start_scan');
  } catch (e) { setBusy(false); showError(e); }
}

/* ---------- result page ---------- */
function itemHtml(m, it) {
  const extra = it.extra.length ? `<div class="it-extra" title="${esc(it.extra.join('\n'))}">사본: ${esc(it.extra.join(' · '))}</div>` : '';
  return `<div class="it">
    <div class="it-main">
      <div class="it-path" title="${esc(it.path)}"><bdi>${esc(it.path)}</bdi></div>
      <div class="it-note">${esc(it.note)} · ${size(it.size)}</div>${extra}
    </div>
    <span class="it-save">-${size(it.saving)}</span>
    <span class="it-act">
      <button class="btn ghost sm icon" data-act="reveal" data-path="${esc(it.path)}" title="탐색기에서 열기">${ic('eye')}</button>
      <button class="btn ghost sm icon" data-act="exclude" data-path="${esc(m.id === 'wof' || m.id === 'cleanup' ? it.path : it.path.replace(/\\[^\\]*$/, ''))}" title="이 폴더 제외">${ic('ban')}</button>
    </span>
  </div>`;
}

function methodHtml(m) {
  const tried = m.tried.length
    ? `<div class="tried"><span class="t-label">시도한 것</span>${m.tried.map((t) => `<div class="t-row ${t.ok ? 't-ok' : 't-no'}">${ic(t.ok ? 'check' : 'ban')}<span class="t-name" title="${esc(t.label)}">${esc(t.label)}</span><span class="t-det">${esc(t.detail)}</span></div>`).join('')}</div>`
    : '';
  const showAll = st.open[m.id];
  const shown = showAll ? m.items : m.items.slice(0, 8);
  const rest = m.items.length - shown.length + (showAll ? 0 : 0);
  const items = m.items.length
    ? `<div class="items">${shown.map((it) => itemHtml(m, it)).join('')}${
      rest > 0 ? `<button class="more" data-act="more" data-m="${m.id}">${num(rest)}개 더 보기</button>` : ''}${
      showAll && m.more ? `<div class="more">큰 것 ${m.items.length}개만 보여요 · 나머지 ${num(m.more)}개도 함께 적용돼요</div>` : ''}</div>`
    : '';
  const off = !m.enabled;
  const can = m.enabled && m.count > 0 && !st.busy;
  return `<section class="card mc ${off ? 'off' : ''} ${m.saving ? '' : 'zero'}">
    <div class="mc-head">
      <span class="m-ic">${ic(METHOD_IC[m.id])}</span>
      <div class="mc-title"><h3>${esc(m.title)}</h3><p>${esc(m.desc)}</p></div>
      <div class="mc-save"><b>${off ? '꺼 둠' : m.saving ? `-${size(m.saving)}` : '0'}</b><small>${off ? '범위에서 켤 수 있어요' : `${num(m.count)}${m.id === 'dupes' ? '묶음' : m.id === 'wof' ? '개 파일' : '곳'}`}</small></div>
    </div>
    ${off ? '' : tried}${off ? '' : items}
    ${off ? '' : `<div class="mc-foot"><span class="help">${esc(m.undo_note)}</span><button class="btn ${m.id === 'cleanup' ? '' : 'primary'}" data-act="apply" data-m="${m.id}" ${can ? '' : 'disabled'}>${esc(m.apply_label)}</button></div>`}
  </section>`;
}

function renderResult() {
  const r = st.report;
  $('#r-empty').hidden = !!r;
  $('#r-body').hidden = !r;
  $('#btn-rescan').disabled = st.busy || !st.settings;
  const badge = $('#nav-saving');
  badge.hidden = !r || !r.saving;
  if (!r) { $('#r-sub').textContent = '분석한 뒤에 여기에 나와요.'; return; }
  badge.textContent = size(r.saving).replace(' ', '');
  $('#r-sub').textContent = r.scopes.join(' · ');
  $('#s-num').textContent = size(r.saving);
  $('#s-meta').innerHTML = `<span>파일 ${num(r.files)}개 · ${size(r.bytes)} 살펴봄 · ${(r.elapsed_ms / 1000).toFixed(1)}초</span><span>방법끼리 겹치는 파일이 있어 실제로는 조금 적을 수 있어요</span>`;
  $('#r-methods').innerHTML = r.methods.map(methodHtml).join('');
  const prot = r.excluded.filter((e) => e.protective);
  const gain = r.excluded.filter((e) => !e.protective);
  const exRow = (e) => `<div class="ex ${e.protective ? '' : 'gain'}" title="${esc(e.examples.join('\n'))}">
      <span class="pill">${esc(e.method_label)}</span><span class="ex-label">${esc(e.label)}</span>
      <span class="ex-n">${num(e.count)}개</span><span class="ex-b">${e.bytes ? size(e.bytes) : ''}</span></div>`;
  $('#r-excluded').innerHTML =
    (prot.length ? `<div class="ex-head">망가질 수 있어서 뺌</div>${prot.map(exRow).join('')}` : '') +
    (gain.length ? `<div class="ex-head">효과가 없어서 뺌</div>${gain.map(exRow).join('')}` : '') ||
    '<div class="empty sm">뺀 것이 없어요.</div>';
  $('#r-not').innerHTML = r.not_offered.map((n) => `<div class="no"><b>${esc(n.title)}</b><span class="no-gain">${esc(n.gain)}</span><span class="no-why">${esc(n.reason)}</span></div>`).join('');
}

async function applyMethod(id) {
  const m = st.report && st.report.methods.find((x) => x.id === id);
  if (!m) return;
  if (m.confirm && !(await confirmBox(`${m.title}`, m.confirm, m.apply_label))) return;
  try {
    setBusy(true, `${m.title} 적용 준비 중`);
    await api.invoke('apply', { method: id });
  } catch (e) { setBusy(false); showError(e); }
}

/* ---------- history ---------- */
function renderHistory() {
  const h = st.history;
  $('#hist').hidden = !h.length;
  $('#hist-empty').hidden = !!h.length;
  $('#hist').innerHTML = h.map((o) => `<div class="h-row">
    <span class="h-time">${when(o.time)}</span>
    <div class="h-main"><b>${esc(o.title)}</b> <span class="pill">${num(o.count)}개</span>${o.undone ? ' <span class="pill">되돌림</span>' : ''}<p>${esc(o.undo)}</p></div>
    <span class="h-save">-${size(o.saved)}</span>
    ${o.can_undo ? `<button class="btn sm" data-act="undo" data-id="${o.id}" ${st.busy ? 'disabled' : ''}>${ic('undo')}압축 풀기</button>` : '<span></span>'}
  </div>`).join('');
}

/* ---------- events ---------- */
document.addEventListener('click', async (ev) => {
  const b = ev.target.closest('[data-act],[data-page]');
  if (!b) return;
  if (b.dataset.page) { go(b.dataset.page); return; }
  const s = st.settings;
  const i = Number(b.dataset.i);
  switch (b.dataset.act) {
    case 'toggle': ev.preventDefault(); s.scopes[i].on = !s.scopes[i].on; await saveSettings(); break;
    case 'remove-scope': s.scopes.splice(i, 1); await saveSettings(); break;
    case 'remove-ex': s.excludes.splice(i, 1); await saveSettings(); break;
    case 'add-drive': s.scopes.push({ path: b.dataset.path, on: true }); await saveSettings(); break;
    case 'reveal': api.invoke('reveal', { path: b.dataset.path }).catch(showError); break;
    case 'more': st.open[b.dataset.m] = true; renderResult(); break;
    case 'apply': applyMethod(b.dataset.m); break;
    case 'exclude':
      try {
        const [settings, report] = await api.invoke('exclude_path', { path: b.dataset.path });
        st.settings = settings;
        st.report = report;
        renderScope();
        renderResult();
        toast('제외했어요. 다음 분석부터도 빠져요.');
      } catch (e) { showError(e); }
      break;
    case 'undo':
      try {
        setBusy(true, '압축 푸는 중');
        await api.invoke('undo', { id: Number(b.dataset.id) });
      } catch (e) { setBusy(false); showError(e); }
      break;
  }
});

document.querySelectorAll('#methods .m-row').forEach((row) => {
  row.addEventListener('click', async (ev) => {
    ev.preventDefault();
    const t = row.querySelector('.toggle');
    st.settings.methods[t.dataset.m] = !st.settings.methods[t.dataset.m];
    await saveSettings();
  });
});
document.querySelectorAll('#cpu-seg button').forEach((b) => {
  b.addEventListener('click', async () => {
    st.settings.cpu_limit = Number(b.dataset.cpu);
    await saveSettings();
  });
});
$('#proj-row').addEventListener('click', async (ev) => {
  ev.preventDefault();
  st.settings.protect_projects = st.settings.protect_projects === false;
  await saveSettings();
});
$('#boost-row').addEventListener('click', async (ev) => {
  ev.preventDefault();
  if (st.busy) return;
  st.settings.boost = !st.settings.boost;
  await saveSettings();
});
$('#min-age').addEventListener('change', async (ev) => {
  const v = Math.max(0, Math.min(3650, Math.round(Number(ev.target.value) || 0)));
  st.settings.min_age_days = v;
  await saveSettings();
});
$('#btn-add-scope').onclick = () => pickInto('scope');
$('#btn-add-ex').onclick = () => pickInto('ex');
$('#btn-scan').onclick = startScan;
$('#btn-rescan').onclick = startScan;
$('#btn-go-scope').onclick = () => go('scope');
$('#w-cancel').onclick = () => api.invoke('cancel');
$('#errclose').onclick = () => { $('#errbar').hidden = true; };
$('#btn-min').onclick = () => api.win().minimize();
$('#btn-max').onclick = () => api.win().toggleMaximize();
$('#btn-close').onclick = () => api.win().close();

api.listen('progress', (e) => onProgress(e.payload));
api.listen('scan-done', (e) => {
  st.report = e.payload;
  st.open = {};
  setBusy(false);
  go('result');
  toast(`분석 끝 · 아낄 수 있는 용량 ${size(st.report.saving)}`);
});
api.listen('apply-done', (e) => {
  const { result: r, report, history, volumes } = e.payload;
  st.report = report;
  st.history = history;
  st.volumes = volumes;
  setBusy(false);
  renderDrives();
  const why = r.skipped.map((s) => `${s.reason} ${num(s.count)}개`).join(', ');
  toast(`${num(r.done)}개 적용 · ${size(r.saved)} 줄였어요${r.cancelled ? ' (취소함)' : ''}${why ? ` · 건너뜀: ${why}` : ''}`, why ? 7000 : 3200);
});
api.listen('undo-done', (e) => {
  const { done, failed, history, volumes } = e.payload;
  st.history = history;
  st.volumes = volumes;
  setBusy(false);
  renderDrives();
  toast(`${num(done)}개 압축을 풀었어요${failed ? ` · ${num(failed)}개 실패` : ''}`);
});
api.listen('work-error', (e) => {
  setBusy(false);
  if (e.payload === '취소했어요.') toast('취소했어요.');
  else showError(e.payload);
});

// macOS: its own wording (data-mac), and no boost mode (it lowers other Windows processes)
const IS_MAC = /Mac/.test(navigator.platform || navigator.userAgent);
function applyPlatform() {
  if (!IS_MAC) return;
  document.body.classList.add('mac');
  for (const el of document.querySelectorAll('[data-mac]')) el.textContent = el.dataset.mac;
  const boost = document.getElementById('boost-row');
  if (boost) boost.hidden = true;
}

async function init() {
  applyPlatform();
  hydrateIcons();
  try {
    const s = await api.invoke('get_state');
    st.settings = s.settings;
    st.volumes = s.volumes;
    st.report = s.report;
    st.history = s.history;
    st.busy = s.busy;
  } catch (e) { showError(e); }
  renderDrives();
  setBusy(st.busy, '작업 중');
  if (st.report) go('result');
}
init();
