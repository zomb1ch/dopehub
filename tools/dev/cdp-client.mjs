// Development helper: talk to the WebView2 DevTools protocol of a debug build
// launched with DOPE_HUB_DEBUG_PORT. Used for automated UI checks and docs
// screenshots. Never used by the shipped application.
import fs from "node:fs";

export async function connectCdp(port = 9333, { timeoutMs = 30000 } = {}) {
  const deadline = Date.now() + timeoutMs;
  let targets = null;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(2000) });
      const all = await response.json();
      targets = all.filter((target) => target.type === "page" && target.webSocketDebuggerUrl);
      if (targets.length > 0) break;
    } catch (error) {
      lastError = error;
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  if (!targets || targets.length === 0) {
    throw new Error(`WebView2 CDP endpoint not available on port ${port}: ${lastError?.message || "no page targets"}`);
  }
  const target = targets.find((item) => /localhost|tauri|dopehub|index|html/i.test(item.url)) || targets[0];
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.addEventListener("open", resolve, { once: true });
    socket.addEventListener("error", (event) => reject(new Error(`CDP websocket error: ${event.message || "unknown"}`)), { once: true });
  });
  let nextId = 1;
  const pending = new Map();
  const consoleMessages = [];
  socket.addEventListener("message", (event) => {
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    if (message.id && pending.has(message.id)) {
      const { resolve, reject } = pending.get(message.id);
      pending.delete(message.id);
      if (message.error) reject(new Error(`${message.error.message} (${message.error.code})`));
      else resolve(message.result);
      return;
    }
    if (message.method === "Runtime.consoleAPICalled") {
      consoleMessages.push({ type: message.params.type, args: message.params.args.map((arg) => arg.value ?? arg.description) });
    }
    if (message.method === "Runtime.exceptionThrown") {
      consoleMessages.push({ type: "exception", args: [message.params.exceptionDetails.text, message.params.exceptionDetails.exception?.description] });
    }
  });
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
  await send("Page.enable");
  await send("Runtime.enable");

  const evaluate = async (expression, { awaitPromise = true } = {}) => {
    const result = await send("Runtime.evaluate", {
      expression,
      awaitPromise,
      returnByValue: true,
      userGesture: true,
    });
    if (result.exceptionDetails) {
      throw new Error(`JS error: ${result.exceptionDetails.exception?.description || result.exceptionDetails.text}`);
    }
    return result.result?.value;
  };

  const waitFor = async (expression, { timeout = 15000, interval = 120 } = {}) => {
    const end = Date.now() + timeout;
    while (Date.now() < end) {
      try {
        if (await evaluate(expression, { awaitPromise: false })) return true;
      } catch {
        // page may be reloading
      }
      await new Promise((resolve) => setTimeout(resolve, interval));
    }
    throw new Error(`Timed out waiting for: ${expression}`);
  };

  const screenshot = async (filePath) => {
    const result = await send("Page.captureScreenshot", { format: "png", fromSurface: true, captureBeyondViewport: false });
    const buffer = Buffer.from(result.data, "base64");
    fs.writeFileSync(filePath, buffer);
    return { filePath, bytes: buffer.length };
  };

  const invoke = async (cmd, args = {}) => {
    const id = 900000 + Math.floor(Math.random() * 90000);
    return evaluate(
      `new Promise((resolve) => {
        const id = ${id};
        const previous = window.__hubEvent;
        let settled = false;
        window.__hubEvent = (event) => {
          previous(event);
          if (settled) return;
          if (event.type === "response" && event.id === id) {
            settled = true;
            window.__hubEvent = previous;
            resolve(event.payload);
          }
        };
        window.ipc.postMessage(JSON.stringify({ id, cmd: ${JSON.stringify(cmd)}, args: ${JSON.stringify(args)} }));
        setTimeout(() => { if (!settled) { settled = true; window.__hubEvent = previous; resolve({ ok: false, error: "CDP invoke timeout" }); } }, 120000);
      })`,
    );
  };

  const clickText = async (text, selector = "button") => {
    const result = await evaluate(
      `(() => {
        const nodes = [...document.querySelectorAll(${JSON.stringify(selector)})];
        const node = nodes.find((el) => (el.textContent || "").replace(/\\s+/g, " ").trim() === ${JSON.stringify(text)})
          || nodes.find((el) => (el.textContent || "").replace(/\\s+/g, " ").trim().includes(${JSON.stringify(text)}));
        if (!node) return { ok: false, available: nodes.map((el) => (el.textContent || "").replace(/\\s+/g, " ").trim()).slice(0, 25) };
        node.click();
        return { ok: true, text: (node.textContent || "").trim() };
      })()`,
      { awaitPromise: false },
    );
    if (!result?.ok) throw new Error(`Button "${text}" not found. Available: ${JSON.stringify(result?.available)}`);
    return result.text;
  };

  const setInput = async (selector, value) => {
    const result = await evaluate(
      `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return { ok: false };
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
        if (setter) setter.call(el, ${JSON.stringify(value)}); else el.value = ${JSON.stringify(value)};
        el.dispatchEvent(new Event(${el.tagName === "SELECT" ? '"change"' : '"input"'}, { bubbles: true }));
        return { ok: true, value: el.value };
      })()`,
      { awaitPromise: false },
    );
    if (!result?.ok) throw new Error(`Input not found: ${selector}`);
    return result.value;
  };

  const setInputByLabel = async (labelText, value) => {
    const result = await evaluate(
      `(() => {
        const labels = [...document.querySelectorAll("label")];
        const label = labels.find((el) => (el.textContent || "").trim() === ${JSON.stringify(labelText)} || (el.textContent || "").trim().startsWith(${JSON.stringify(labelText)}));
        if (!label) return { ok: false, labels: labels.map((el) => (el.textContent || "").trim()).slice(0, 30) };
        const field = label.closest(".form-field");
        const el = (field && field.querySelector("input, textarea, select")) || label.querySelector("input, textarea, select");
        if (!el) return { ok: false, reason: "no input in field" };
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : el.tagName === "SELECT" ? HTMLSelectElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
        if (setter) setter.call(el, ${JSON.stringify(value)}); else el.value = ${JSON.stringify(value)};
        el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input", { bubbles: true }));
        return { ok: true, value: el.value };
      })()`,
      { awaitPromise: false },
    );
    if (!result?.ok) throw new Error(`Input for label "${labelText}" not found: ${JSON.stringify(result)}`);
    return result.value;
  };

  const bodyText = () => evaluate(`document.body.innerText`, { awaitPromise: false });
  const close = () => {
    try {
      socket.close();
    } catch {
      // ignore
    }
  };
  return { send, evaluate, waitFor, screenshot, invoke, clickText, setInput, setInputByLabel, bodyText, consoleMessages, close };
}
