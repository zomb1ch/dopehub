import type { HubEvent } from "./types";

type Pending = { resolve: (value: unknown) => void; reject: (reason: Error) => void };

const pending = new Map<number, Pending>();
const listeners = new Set<(event: HubEvent) => void>();
let sequence = 0;

declare global {
  interface Window {
    __hubEvent?: (event: HubEvent) => void;
    ipc?: { postMessage: (message: string) => void };
  }
}

window.__hubEvent = (event: HubEvent) => {
  if (event.type === "response") {
    const waiter = pending.get(event.id);
    if (!waiter) return;
    pending.delete(event.id);
    if (event.payload.ok) {
      waiter.resolve(event.payload.data);
    } else {
      waiter.reject(new Error(event.payload.error || "Неизвестная ошибка ядра"));
    }
    return;
  }
  for (const listener of listeners) {
    try {
      listener(event);
    } catch (error) {
      console.error("Hub event listener failed", error);
    }
  }
};

export function onHubEvent(listener: (event: HubEvent) => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function invoke<T = unknown>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const id = ++sequence;
  return new Promise<T>((resolve, reject) => {
    const bridge = window.ipc;
    if (!bridge) {
      reject(new Error("Мост DopeHub недоступен. Запустите приложение через DopeHub.exe."));
      return;
    }
    pending.set(id, {
      resolve: (value) => resolve(value as T),
      reject,
    });
    try {
      bridge.postMessage(JSON.stringify({ id, cmd, args }));
    } catch (error) {
      pending.delete(id);
      reject(error instanceof Error ? error : new Error(String(error)));
      return;
    }
    // Safety net: downloads may take minutes, but nothing should hang forever.
    window.setTimeout(() => {
      if (pending.delete(id)) {
        reject(new Error("Ядро DopeHub не ответило вовремя. Попробуйте ещё раз."));
      }
    }, 10 * 60 * 1000);
  });
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "Неизвестная ошибка";
}

export function normalizeError(error: string): string {
  // Rust's anyhow alternate formatting joins the chain with ": " which reads
  // well in most cases. Strip our internal sentinel if it ever leaks out.
  return error.replace("__UP_TO_DATE__", "Установлена последняя версия");
}
