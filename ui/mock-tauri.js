// Browser-preview stand-in for the Tauri bridge. Does nothing inside the real app (window.__TAURI__ exists there).
// Flags: ?empty=1 범위·결과 없음, ?result=1 결과 화면부터.
(function () {
  if (window.__TAURI__) return;
  const q = new URLSearchParams(location.search);
  const GB = 1024 ** 3, MB = 1024 ** 2;
  const empty = q.get('empty') === '1';
  let settings = {
    scopes: empty ? [] : [{ path: 'D:\\03_ProgramFiles', on: true }, { path: 'C:\\Users\\me\\Downloads', on: true }, { path: 'E:\\Backup', on: false }],
    excludes: empty ? [] : ['D:\\03_ProgramFiles\\10_AxnoxSeries\\Axnox_Sounds\\Build'],
    min_age_days: 14,
    cpu_limit: 50,
    boost: false,
    protect_projects: true,
    methods: { cleanup: true, dupes: true, wof: true, png: true },
  };
  const volumes = [
    { root: 'C:\\', fs: 'NTFS', total: 476 * GB, free: 61 * GB },
    { root: 'D:\\', fs: 'NTFS', total: 931 * GB, free: 732 * GB },
    { root: 'E:\\', fs: 'exFAT', total: 119 * GB, free: 40 * GB },
  ];
  const report = {
    files: 1284511, bytes: 214 * GB, elapsed_ms: 48200, saving: 0,
    scopes: ['D:\\03_ProgramFiles', 'C:\\Users\\me\\Downloads'],
    methods: [
      { id: 'cleanup', title: '다시 생기는 폴더 정리', desc: '빌드 결과·캐시·임시 파일처럼 지워도 필요할 때 다시 만들어지는 것을 지워요.', enabled: true, saving: 21.4 * GB, count: 4,
        tried: [{ label: '캐시·빌드 폴더 (CACHEDIR.TAG)', detail: '2곳 · 19.8 GB', ok: true }, { label: 'node_modules', detail: '1곳 · 1.2 GB', ok: true }, { label: '7일 지난 임시 파일', detail: '1곳 · 412 MB', ok: true }],
        items: [
          { path: 'D:\\03_ProgramFiles\\10_AxnoxSeries\\Axnox_Sounds\\target', size: 16.1 * GB, saving: 16.1 * GB, note: '캐시·빌드 폴더 (CACHEDIR.TAG) · 파일 48211개', extra: [] },
          { path: 'D:\\03_ProgramFiles\\Old\\game-tools\\target', size: 3.7 * GB, saving: 3.7 * GB, note: '캐시·빌드 폴더 (CACHEDIR.TAG) · 파일 9120개', extra: [] },
          { path: 'D:\\03_ProgramFiles\\web-site\\node_modules', size: 1.2 * GB, saving: 1.2 * GB, note: 'node_modules · 파일 81022개', extra: [] },
          { path: 'C:\\Users\\me\\AppData\\Local\\Temp', size: 412 * MB, saving: 412 * MB, note: '7일 지난 임시 파일 · 파일 3120개', extra: [] },
        ], more: 0, apply_label: '지우기', undo_note: '휴지통을 거치지 않고 지워요. 다시 빌드·설치하면 생겨요.',
        confirm: '4곳, 21.4 GB를 지웁니다. 휴지통으로 가지 않아요. 다음 빌드·설치 때 다시 만들어집니다.' },
      { id: 'dupes', title: '중복 파일', desc: '내용이 바이트 하나까지 같은 파일을 찾아 하나만 남겨요. 프로그램 폴더 안은 찾지 않아요.', enabled: true, saving: 3.2 * GB, count: 37,
        tried: [{ label: '1.0 MB 넘는 파일 8412개', detail: '크기 → 앞부분 해시 → 전체 해시(BLAKE3)로 비교 · 같은 파일 37묶음, 남는 사본 41개', ok: true }],
        items: [
          { path: 'C:\\Users\\me\\Downloads\\Houdini-20.5-win64.exe', size: 1.9 * GB, saving: 1.9 * GB, note: '이 파일은 남기고 사본 1개를 휴지통으로', extra: ['C:\\Users\\me\\Downloads\\Houdini-20.5-win64 (1).exe'] },
          { path: 'C:\\Users\\me\\Downloads\\blender-4.3.zip', size: 380 * MB, saving: 760 * MB, note: '이 파일은 남기고 사본 2개를 휴지통으로', extra: ['C:\\Users\\me\\Downloads\\old\\blender-4.3.zip', 'C:\\Users\\me\\Downloads\\blender-4.3 (1).zip'] },
          ...Array.from({ length: 12 }, (_, i) => ({ path: `C:\\Users\\me\\Downloads\\vfx-ref\\clip_${String(i + 1).padStart(2, '0')}.mp4`, size: (40 - i) * MB, saving: (40 - i) * MB, note: '이 파일은 남기고 사본 1개를 휴지통으로', extra: [`D:\\03_ProgramFiles\\refs\\clip_${String(i + 1).padStart(2, '0')}.mp4`] })),
        ], more: 0, apply_label: '사본을 휴지통으로', undo_note: '사본은 휴지통으로 가요. 휴지통에서 되살릴 수 있어요.', confirm: null },
      { id: 'wof', title: '투명 압축 (Windows WOF)', desc: '파일을 압축한 채로 그대로 써요. 프로그램·게임도 평소처럼 열리고, 압축 풀기 없이 읽혀요.', enabled: true, saving: 14.6 * GB, count: 186403,
        tried: [
          { label: 'D:\\ 실행 파일·라이브러리 · 표본 40개 61.2 MB', detail: 'XPRESS4K 38% · XPRESS8K 42% · XPRESS16K 44% · LZX 46% → XPRESS16K (가장 작은 LZX와 2%p 차이라 더 빠른 쪽)', ok: true },
          { label: 'D:\\ 텍스트·코드 · 표본 40개 9.8 MB', detail: 'XPRESS4K 61% · XPRESS8K 66% · XPRESS16K 68% · LZX 77% → LZX', ok: true },
          { label: 'D:\\ 기타 데이터 · 표본 40개 63.9 MB', detail: 'XPRESS4K 3% · XPRESS8K 3% · XPRESS16K 4% · LZX 4% → 5% 못 줄여 제외', ok: false },
          { label: 'C:\\ 텍스트·코드 · 표본 22개 3.1 MB', detail: 'XPRESS4K 58% · XPRESS8K 63% · XPRESS16K 64% · LZX 72% → LZX', ok: true },
        ],
        items: [
          { path: 'D:\\03_ProgramFiles\\Unity\\Hub\\Editor\\6000.0.30f1\\Editor\\Data\\Tools', size: 4.1 * GB, saving: 1.8 * GB, note: '파일 1203개 · XPRESS16K', extra: [] },
          { path: 'D:\\03_ProgramFiles\\Epic Games\\UE_5.5\\Engine\\Binaries\\Win64', size: 7.9 * GB, saving: 3.5 * GB, note: '파일 2210개 · XPRESS16K', extra: [] },
          { path: 'D:\\03_ProgramFiles\\Epic Games\\UE_5.5\\Engine\\Source\\Runtime', size: 2.2 * GB, saving: 1.7 * GB, note: '파일 30122개 · LZX', extra: [] },
          ...Array.from({ length: 20 }, (_, i) => ({ path: `D:\\03_ProgramFiles\\Blender Foundation\\Blender 4.3\\4.3\\python\\lib\\pkg${i}`, size: (300 - i * 9) * MB, saving: (180 - i * 6) * MB, note: `파일 ${400 - i * 11}개 · LZX`, extra: [] })),
        ], more: 1840, apply_label: '압축하기', undo_note: '기록에서 언제든 압축을 풀 수 있어요. 프로그램이 파일을 새로 쓰면 그 파일은 저절로 풀려요.', confirm: null },
      { id: 'png', title: 'PNG 무손실 최적화', desc: '픽셀은 하나도 안 바꾸고 PNG 압축만 더 세게 다시 해요. 3% 넘게 줄어든 파일만 바꿔요.', enabled: true, saving: 96 * MB, count: 214,
        tried: [{ label: '표본 12개 18.4 MB', detail: 'oxipng 무손실 → 15.1 MB (18% 줄어듦)', ok: true }],
        items: [{ path: 'C:\\Users\\me\\Downloads\\screenshots\\shader-graph-01.png', size: 3.1 * MB, saving: 0.6 * MB, note: '화질 그대로, 압축만 다시', extra: [] }], more: 0,
        apply_label: '최적화하기', undo_note: '원본은 휴지통으로 가요. 휴지통에서 되살릴 수 있어요.', confirm: null },
    ],
    excluded: [
      { method: 'all', method_label: '전체', reason: 'recent', label: '최근에 바뀐 파일', protective: true, count: 20331, bytes: 18.2 * GB, examples: ['D:\\03_ProgramFiles\\10_AxnoxSeries\\WorkList.md'] },
      { method: 'cleanup', method_label: '정리', reason: 'busy', label: '빌드·작업 중일 수 있는 폴더 (24시간 안에 바뀜)', protective: true, count: 1, bytes: 16 * GB, examples: ['D:\\03_ProgramFiles\\10_AxnoxSeries\\Axnox_Storage\\target'] },
      { method: 'wof', method_label: '투명 압축', reason: 'volatile', label: '자주 바뀌는 파일 (DB·로그·가상 디스크·드라이버)', protective: true, count: 812, bytes: 3.4 * GB, examples: [] },
      { method: 'all', method_label: '모든 방법', reason: 'work_project', label: '작업 중인 프로젝트·작업 파일 (Unity·Unreal·Blender 등)', protective: true, count: 3, bytes: 18.4 * GB, examples: ['D:\\01_Study\\01_Unity\\ClassRomm Project'] },
      { method: 'png', method_label: 'PNG', reason: 'app_folder', label: '프로그램 폴더 안', protective: true, count: 9120, bytes: 1.1 * GB, examples: [] },
      { method: 'all', method_label: '전체', reason: 'link', label: '바로가기·정션 (다른 곳을 가리킴)', protective: true, count: 14, bytes: 0, examples: [] },
      { method: 'all', method_label: '전체', reason: 'user_excluded', label: '직접 제외한 폴더', protective: true, count: 1, bytes: 0, examples: [] },
      { method: 'wof', method_label: '투명 압축', reason: 'media', label: '이미 압축된 형식 (사진·영상·음악·zip)', protective: false, count: 31022, bytes: 88 * GB, examples: [] },
      { method: 'wof', method_label: '투명 압축', reason: 'low_gain', label: '시도해 보니 거의 안 줄어듦', protective: false, count: 9921, bytes: 12 * GB, examples: [] },
      { method: 'wof', method_label: '투명 압축', reason: 'tiny', label: '너무 작은 파일 (8KB 미만)', protective: false, count: 401220, bytes: 1.2 * GB, examples: [] },
    ],
    not_offered: [
      { title: 'JPEG → JPEG XL 바꾸기', gain: '사진 약 20%', reason: '.jxl을 못 여는 프로그램이 많아요 (사진 보기, 메신저, 웹 업로드).' },
      { title: '영상·음악 다시 인코딩 (AV1·HEVC·Opus)', gain: '영상 40~60%', reason: '화질·음질이 떨어지고 원본으로 되돌릴 수 없어요.' },
      { title: '중복을 하드링크로 묶기', gain: '중복과 같음', reason: '한쪽을 고치면 다른 쪽도 같이 바뀌어요. 대신 남는 사본을 휴지통으로 보내요.' },
      { title: 'NTFS 기본 압축 (LZNT1)', gain: '투명 압축보다 적음', reason: '덜 줄고, 파일을 고칠 때마다 조각나서 느려져요.' },
      { title: 'zip·docx·pdf 안쪽 다시 압축', gain: '5~20%', reason: '파일 형식이 깨지거나 서명이 맞지 않게 될 수 있어요.' },
      { title: 'Windows 폴더 압축', gain: '수 GB', reason: '업데이트·부팅 문제가 생길 수 있어요. Windows 자체 기능(compact /compactos)으로만 하세요.' },
    ],
  };
  report.saving = report.methods.reduce((n, m) => n + m.saving, 0);
  let current = q.get('result') === '1' ? report : null;
  let history = [
    { id: 1, time: Math.floor(Date.now() / 1000) - 86400, method: 'wof', title: '투명 압축', count: 4120, saved: 2.1 * GB, undo: '앱에서 압축을 풀 수 있어요', can_undo: true, undone: false },
    { id: 2, time: Math.floor(Date.now() / 1000) - 3 * 86400, method: 'cleanup', title: '다시 생기는 폴더 정리', count: 7, saved: 111 * GB, undo: '다시 빌드·설치하면 다시 생겨요', can_undo: false, undone: false },
  ];
  if (empty) history = [];
  const listeners = {};
  const emit = (evt, payload) => (listeners[evt] || []).forEach((f) => f({ payload }));
  let timer = null;
  function fakeWork(steps, done) {
    let i = 0;
    clearInterval(timer);
    timer = setInterval(() => {
      i++;
      emit('progress', steps(i));
      if (i >= 25) { clearInterval(timer); done(); }
    }, 80);
  }
  const h = {
    get_state: () => ({ settings, volumes, report: current, history, busy: false, data_dir: 'C:\\Users\\me\\AppData\\Roaming\\AxNox Storage' }),
    save_settings: (a) => (settings = JSON.parse(JSON.stringify(a.settings))),
    pick_folder: () => 'D:\\Games',
    reveal: () => {},
    start_scan: () => fakeWork(
      (i) => i < 15 ? { phase: '파일 살펴보는 중', files: i * 51234, bytes: i * 8.1 * GB, done: 0, total: 0, current: `D:\\03_ProgramFiles\\Epic Games\\UE_5.5\\Engine\\file${i}.uasset` }
        : { phase: '압축 방식 시험 중 · D:\\ 텍스트·코드', files: 1284511, bytes: 214 * GB, done: i - 14, total: 11, current: '' },
      () => { current = report; emit('scan-done', report); }),
    cancel: () => { clearInterval(timer); emit('work-error', '취소했어요.'); },
    exclude_path: (a) => {
      settings.excludes.push(a.path);
      for (const m of current.methods) m.items = m.items.filter((it) => !it.path.startsWith(a.path));
      return [settings, current];
    },
    apply: (a) => fakeWork(
      (i) => ({ phase: '투명 압축하는 중', files: 0, bytes: 0, done: i * 100, total: 2500, current: `D:\\03_ProgramFiles\\x\\f${i}.dll` }),
      () => {
        const m = current.methods.find((x) => x.id === a.method);
        const saved = m.saving * 0.93;
        history.unshift({ id: Date.now(), time: Math.floor(Date.now() / 1000), method: m.id, title: m.title, count: m.count, saved, undo: m.id === 'wof' ? '앱에서 압축을 풀 수 있어요' : '원본은 휴지통에 있어요', can_undo: m.id === 'wof', undone: false });
        m.items = []; m.count = 0; m.saving = 0; m.tried = m.tried;
        current.saving = current.methods.reduce((n, x) => n + x.saving, 0);
        emit('apply-done', { result: { method: m.id, done: 2312, saved, skipped: [{ reason: '다른 프로그램이 쓰는 중', count: 12 }], cancelled: false }, report: current, history, volumes });
      }),
    undo: (a) => fakeWork((i) => ({ phase: '압축 푸는 중', done: i * 160, total: 4000 }), () => {
      const o = history.find((x) => x.id === a.id); o.undone = true; o.can_undo = false;
      emit('undo-done', { done: 4120, failed: 0, history, volumes });
    }),
  };
  const win = { close() {}, minimize() {}, toggleMaximize() {} };
  window.__TAURI__ = {
    core: { invoke: async (cmd, args = {}) => { if (!h[cmd]) throw new Error('mock: ' + cmd); return h[cmd](args); } },
    event: { listen: async (evt, fn) => { (listeners[evt] = listeners[evt] || []).push(fn); return () => {}; } },
    window: { getCurrentWindow: () => win },
  };
})();
