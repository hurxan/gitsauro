// Stands in for Tauri's IPC: commands go to the ui_bridge HTTP server, events and
// native dialogs are faked. Tests set `window.__gz.nextDialog` to answer the folder picker
// and `window.__gz.delays` to slow down chosen commands.
const BRIDGE = "http://127.0.0.1:1430";

type Cb = (payload: unknown) => void;
const callbacks = new Map<number, Cb>();
let nextId = 1;
const gz = { nextDialog: null as string | null, calls: [] as string[], delays: {} as Record<string, number[]>, sendDelays: {} as Record<string, number[]>, emit(event: string, payload: unknown) {
  for (const [id, l] of listeners) if (l === event) callbacks.get(id)?.({ event, id, payload });
} };
const listeners = new Map<number, string>();
(window as unknown as { __gz: typeof gz }).__gz = gz;

(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  transformCallback(cb: Cb) {
    const id = nextId++;
    callbacks.set(id, cb);
    return id;
  },
  unregisterCallback(id: number) {
    callbacks.delete(id);
  },
  async invoke(cmd: string, args: Record<string, unknown> = {}) {
    gz.calls.push(cmd);
    if (cmd === "plugin:event|listen") {
      listeners.set(args.handler as number, args.event as string);
      return args.handler;
    }
    if (cmd.startsWith("plugin:event|")) return null;
    if (cmd === "plugin:dialog|open") return gz.nextDialog;
    if (cmd.startsWith("plugin:")) return null;
    // `__gz.sendDelays` holds a request back before it reaches the backend (reorders execution).
    const hold = gz.sendDelays[cmd]?.shift();
    if (hold) await new Promise((r) => setTimeout(r, hold));
    const res = await fetch(BRIDGE, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ cmd, args }) });
    const body = await res.json();
    // Tests queue delays per command (`__gz.delays.blame = [1500]`) to make replies arrive out of order.
    const wait = gz.delays[cmd]?.shift();
    if (wait) await new Promise((r) => setTimeout(r, wait));
    if ("err" in body) throw body.err;
    return body.ok;
  },
};

await import("../../src/main.ts");
