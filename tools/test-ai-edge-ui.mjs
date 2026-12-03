// Production frontend in an isolated Edge profile; IPC doubles never launch tools
// or read/write real application settings. All browser data stays in the workspace.
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { spawn } from "node:child_process";

const root = fileURLToPath(new URL("../", import.meta.url));
const output = path.join(root, "src-tauri/target/ai-edge-ui");
fs.mkdirSync(output, { recursive: true });
const profile = fs.mkdtempSync(path.join(output, "profile-"));
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const server = http.createServer((request, response) => {
  const relative = new URL(request.url, "http://localhost").pathname;
  const file = path.resolve(root, "dist", relative === "/" ? "index.html" : `.${relative}`);
  if (!file.startsWith(path.join(root, "dist") + path.sep)) { response.writeHead(403).end(); return; }
  const types = { ".js": "text/javascript", ".css": "text/css", ".html": "text/html", ".svg": "image/svg+xml" };
  try { response.writeHead(200, { "content-type": types[path.extname(file)] ?? "application/octet-stream" }).end(fs.readFileSync(file)); }
  catch { response.writeHead(404).end(); }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const reserve = net.createServer();
await new Promise((resolve) => reserve.listen(0, "127.0.0.1", resolve));
const debugPort = reserve.address().port;
await new Promise((resolve) => reserve.close(resolve));
const executable = process.env.DEVHUB_TEST_BROWSER ?? "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const browser = spawn(executable, ["--headless=new", `--remote-debugging-port=${debugPort}`, `--user-data-dir=${profile}`,
  `--disk-cache-dir=${path.join(profile, "cache")}`, "--no-first-run", "--no-default-browser-check", "--disable-background-networking",
  "--disable-component-update", "--disable-crash-reporter", "--disable-features=msEdgeSidebarV2", "about:blank"], {
  windowsHide: true, env: { ...process.env, TEMP: profile, TMP: profile }, stdio: "ignore",
});
browser.on("error", (error) => { console.error(error); });
let socket;
const results = [];
const exceptions = [];
try {
  let tabs;
  for (let attempt = 0; attempt < 100; attempt++) {
    try { tabs = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json(); if (tabs.length) break; } catch { /* startup */ }
    await delay(100);
  }
  assert(tabs?.length, "Isolated browser did not start");
  socket = new WebSocket(tabs.find((tab) => tab.type === "page").webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { socket.addEventListener("open", resolve, { once: true }); socket.addEventListener("error", reject, { once: true }); });
  const pending = new Map();
  let sequence = 0;
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) { const pair = pending.get(message.id); pending.delete(message.id); message.error ? pair.reject(message.error) : pair.resolve(message.result); }
    if (message.method === "Runtime.exceptionThrown") exceptions.push(message.params.exceptionDetails.text + ": " + (message.params.exceptionDetails.exception?.description ?? ""));
  });
  const cdp = (method, params = {}) => new Promise((resolve, reject) => { const id = ++sequence; pending.set(id, { resolve, reject }); socket.send(JSON.stringify({ id, method, params })); });
  const evaluate = async (expression) => {
    const result = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
    return result.result.value;
  };
  const wait = async (expression) => {
    for (let attempt = 0; attempt < 100; attempt++) { if (await evaluate(`!!(${expression})`)) return; await delay(50); }
    console.log(await evaluate(`JSON.stringify({ shown: __shown, calls: __calls.slice(-12), text: document.body.innerText.slice(0, 1000), focused: document.activeElement.id })`));
    throw new Error(`Timed out: ${expression}`);
  };
  const check = (name) => { results.push(name); console.log(`PASS ${name}`); };
  const fixture = function () {
    localStorage.clear(); localStorage.setItem("devhub:last-mode", "ai-configs");
    const callbacks = new Map(), listeners = new Map(); let id = 0;
    window.__shown = false; window.__calls = []; window.__clipboard = null;
    window.__fail = false; window.__hold = false; window.__pending = [];
    window.__settings = {
      settings_version: 2, theme: "dark", editors: [], source_editor: "vscode", conflict_strategy: "ask", backup_days: 7,
      project_config_dirs: [], project_roots: [], hbuilderx_cli_dir: "", hbuilderx_projects: [], hbuilderx_project_groups: [],
      ai_config_tools: [{ id: "claude", name: "Claude", config_dir: "D:\\fixtures\\claude" }, { id: "codex", name: "Codex", config_dir: "D:\\fixtures\\codex" }, { id: "custom", name: "Custom", config_dir: "D:\\fixtures\\custom" }],
      node_services: [], terminal_projects: [], terminal_ai_tools: [], terminal_env_enabled: false, terminal_env_groups: [], terminal_env_active_group_ids: [], open_methods: [], default_open_method_id: "explorer", custom_tools: [],
      launcher: { enabled: true, close_to_tray: true, shortcut: "Ctrl+Alt+Space" },
    };
    window.__rows = [
      { id: "claude", name: "Claude", error: null, connections: [{ label: "全局配置", base_url: "https://example.com/a/very/long/path/that/must/wrap/without/horizontal/overflow", keys: [{ label: "ANTHROPIC_API_KEY", value: "sk-FAKE-SECRET-FOR-TEST-abcd" }], note: null }] },
      { id: "codex", name: "Codex", error: "未找到 config.toml", connections: [] },
    ];
    window.__emit = async (event, payload) => { for (const l of [...listeners.values()].filter((l) => l.event === event)) callbacks.get(l.handler)?.({ event, payload, id: l.id }); };
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (value) => { window.__clipboard = value; } }, configurable: true });
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: location.search ? "ai-edge" : "main" }, currentWebview: { label: location.search ? "ai-edge" : "main" } },
      transformCallback: (callback) => { const n = ++id; callbacks.set(n, callback); return n; }, unregisterCallback: (n) => callbacks.delete(n), convertFileSrc: (s) => s,
      invoke: async (command, args = {}) => {
        window.__calls.push({ command, args });
        if (command === "plugin:event|listen") { const n = ++id; listeners.set(n, { id: n, ...args }); return n; }
        if (command === "plugin:event|unlisten") { listeners.delete(args.eventId); return; }
        if (command === "plugin:window|is_visible") return window.__shown;
        if (command === "get_settings") return structuredClone(window.__settings);
        if (command === "save_settings") { window.__settings = structuredClone(args.settings); await window.__emit("devhub:settings-changed"); return; }
        if (command === "ai_edge_connections") {
          const rows = structuredClone(window.__rows);
          if (window.__hold) return new Promise((resolve) => window.__pending.push(() => resolve(rows)));
          if (window.__fail) throw new Error("fixture failure");
          return rows;
        }
        if (command === "ai_edge_hide" || command === "ai_edge_open_manager") { window.__shown = false; await window.__emit("devhub:ai-edge-visibility", false); return; }
        if (command === "get_ai_config_tool_statuses") return window.__settings.ai_config_tools.map((t) => ({ id: t.id, exists: true, is_dir: true }));
        if (command === "get_ai_config_tool_files") return [];
        if (command === "launcher_take_navigation") return null;
        if (command === "launcher_status") return { registered: true, trayAvailable: true };
        return [];
      },
    };
  };
  await cdp("Page.enable"); await cdp("Runtime.enable");
  await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });
  await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `(${fixture.toString()})()` });
  await cdp("Emulation.setDeviceMetricsOverride", { width: 380, height: 520, deviceScaleFactor: 1, mobile: false });
  const address = process.env.DEVHUB_UI_URL ?? `http://127.0.0.1:${server.address().port}`;
  const show = () => evaluate(`__shown = true; __emit('devhub:ai-edge-visibility', true);`);
  const hide = () => evaluate(`__shown = false; __emit('devhub:ai-edge-visibility', false);`);
  const click = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).click()`);
  await cdp("Page.navigate", { url: `${address}/?ai-edge` });
  await wait(`document.querySelector('header') && __calls.some(c => c.command === 'plugin:window|is_visible')`);
  assert.equal(await evaluate(`__calls.filter(c => c.command === 'ai_edge_connections').length`), 0);
  check("hidden startup does not read credentials");
  await show(); await wait(`document.querySelectorAll('article').length === 2`);
  assert.equal(await evaluate(`document.body.innerText.includes('sk-FAKE-SECRET-FOR-TEST-abcd')`), false);
  assert.equal(await evaluate(`document.body.innerText.includes('未找到 config.toml')`), true);
  assert.equal(await evaluate(`document.documentElement.scrollWidth <= innerWidth`), true);
  check("masked keys, isolated tool errors and long URLs fit the panel");
  await click('[aria-label="复制Claude ANTHROPIC_API_KEY"]');
  await wait(`__clipboard === 'sk-FAKE-SECRET-FOR-TEST-abcd'`);
  check("copy returns the full key while masked");
  await click('[aria-label="显示 Key"]');
  await wait(`document.body.innerText.includes('sk-FAKE-SECRET-FOR-TEST-abcd')`);
  await hide(); await wait(`document.querySelectorAll('article').length === 0`);
  await show(); await wait(`document.querySelectorAll('article').length === 2`);
  assert.equal(await evaluate(`document.body.innerText.includes('sk-FAKE-SECRET-FOR-TEST-abcd')`), false);
  check("hide clears credential data and resets revealed keys");
  await evaluate(`__rows[0].connections[0].base_url = 'https://updated.example';`);
  await click('[aria-label="刷新配置"]'); await wait(`document.body.innerText.includes('https://updated.example')`);
  await evaluate(`__fail = true`); await click('[aria-label="刷新配置"]');
  await wait(`document.querySelector('[role="alert"]') && !document.querySelector('article')`);
  await evaluate(`__fail = false`); await click('[aria-label="刷新配置"]'); await wait(`document.querySelector('article')`);
  check("refresh replaces configuration and failures clear stale copy actions");
  await hide(); await evaluate(`__hold = true`); await show(); await wait(`__pending.length === 1`);
  await hide(); await evaluate(`__pending.shift()(); __hold = false;`); await delay(100);
  assert.equal(await evaluate(`document.querySelectorAll('article').length`), 0);
  check("a late request cannot restore credentials after hiding");
  await show(); await wait(`document.querySelector('article')`);
  const shot = await cdp("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(output, "panel.png"), Buffer.from(shot.data, "base64"));
  await click('[aria-label="管理显示的工具"]'); await wait(`__calls.some(c => c.command === 'ai_edge_open_manager') && !document.querySelector('article')`);
  check("manage action opens the manager and clears the floating panel");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1280, height: 820, deviceScaleFactor: 1, mobile: false });
  await cdp("Page.navigate", { url: `${address}/` });
  await wait(`document.querySelector('[aria-label="在浮窗显示 Claude"]')`);
  assert.equal(await evaluate(`document.querySelector('[aria-label="在浮窗显示 Claude"]').getAttribute('aria-checked')`), "true");
  assert.equal(await evaluate(`document.querySelector('[aria-label="在浮窗显示 Codex"]').getAttribute('aria-checked')`), "true");
  assert.equal(await evaluate(`document.querySelector('[aria-label="在浮窗显示 Custom"]').getAttribute('aria-checked')`), "false");
  await click('[aria-label="在浮窗显示 Claude"]'); await wait(`__settings.ai_config_tools[0].show_in_edge_panel === false`);
  await click('button[title="编辑"]'); await wait(`document.querySelector('[role="dialog"]')`);
  await evaluate(`[...document.querySelectorAll('[role="dialog"] button')].find(b => b.textContent.includes('保存')).click()`);
  await wait(`!document.querySelector('[role="dialog"]')`);
  assert.equal(await evaluate(`__settings.ai_config_tools[0].show_in_edge_panel`), false);
  check("legacy defaults select Claude/Codex and editing preserves explicit deselection");
  await evaluate(`const s = document.querySelector('[aria-label="浮窗位置"]'); s.value = 'left'; s.dispatchEvent(new Event('change', { bubbles: true }));`);
  await wait(`__settings.ai_edge?.side === 'left'`);
  await evaluate(`[...document.querySelectorAll('label')].find(l => l.textContent.includes('启用边缘浮窗')).querySelector('[role="checkbox"]').click()`);
  await wait(`__settings.ai_edge?.enabled === false`);
  check("edge side and enable switch persist through settings");
  const management = await cdp("Page.captureScreenshot", { format: "png" }); fs.writeFileSync(path.join(output, "management.png"), Buffer.from(management.data, "base64"));
  assert.deepEqual(exceptions, []);
  fs.writeFileSync(path.join(output, "results.json"), JSON.stringify({ passed: results, exceptions }, null, 2));
  console.log(`Passed ${results.length} AI edge UI checks.`);
  await cdp("Browser.close");
} finally {
  socket?.close();
  if (browser.exitCode === null) { await delay(500); if (browser.exitCode === null) browser.kill(); }
  server.close();
}
