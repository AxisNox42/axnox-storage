// The only place that touches window.__TAURI__. Everything else calls `api`.
const api = {
  invoke: (cmd, args) => window.__TAURI__.core.invoke(cmd, args),
  listen: (evt, fn) => window.__TAURI__.event.listen(evt, fn),
  win: () => window.__TAURI__.window.getCurrentWindow(),
};
