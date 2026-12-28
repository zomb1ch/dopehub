#!/usr/bin/env node
/**
 * Local development-only mirror for crates.io over plain HTTP.
 *
 * Some sandboxed Windows environments cannot open TLS connections from
 * libcurl (cargo/git), while Node's fetch works. Run this helper on localhost
 * and point a throwaway CARGO_HOME's config.toml at it. Nothing in the
 * shipped application depends on this file.
 */
import http from "node:http";
import { createHash } from "node:crypto";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import process from "node:process";

const port = Number(process.env.MIRROR_PORT || 8765);
const cacheDir = path.resolve(process.env.MIRROR_CACHE || ".cache/crates-mirror");
const upstreams = {
  index: "https://index.crates.io",
  dl: "https://static.crates.io",
  api: "https://crates.io",
};

await mkdir(cacheDir, { recursive: true });

const inflight = new Map();

async function cachedFetch(url, cacheKey, asJson = false) {
  const target = path.join(cacheDir, cacheKey);
  try {
    const data = await readFile(target);
    return data;
  } catch {
    // cache miss
  }
  if (!inflight.has(cacheKey)) {
    inflight.set(
      cacheKey,
      (async () => {
        let lastError;
        for (let attempt = 0; attempt < 4; attempt += 1) {
          try {
            const res = await fetch(url, {
              headers: { "user-agent": "dopehub-dev-mirror (build helper)" },
              signal: AbortSignal.timeout(60_000),
            });
            if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
            const buf = Buffer.from(await res.arrayBuffer());
            if (asJson) JSON.parse(buf.toString("utf8"));
            await mkdir(path.dirname(target), { recursive: true });
            await writeFile(target, buf);
            return buf;
          } catch (error) {
            lastError = error;
            await new Promise((r) => setTimeout(r, 400 * (attempt + 1)));
          }
        }
        throw lastError;
      })().finally(() => inflight.delete(cacheKey)),
    );
  }
  return inflight.get(cacheKey);
}

function cacheKeyFor(urlPath) {
  return createHash("sha256").update(urlPath).digest("hex");
}

const server = http.createServer(async (req, res) => {
  try {
    const url = new URL(req.url, `http://127.0.0.1:${port}`);
    const pathname = decodeURIComponent(url.pathname);
    if (pathname === "/health") {
      res.writeHead(200, { "content-type": "text/plain" });
      res.end("ok");
      return;
    }
    if (pathname === "/index/config.json") {
      // config.json is fetched relative to the index root; keep the declared
      // paths absolute so cargo never has to guess.
      const buf = Buffer.from(
        JSON.stringify({
          dl: `http://127.0.0.1:${port}/crates`,
          api: `http://127.0.0.1:${port}/api`,
        }),
      );
      res.writeHead(200, { "content-type": "application/json", "content-length": buf.length });
      res.end(buf);
      return;
    }
    let upstreamUrl;
    let asJson = false;
    if (pathname.startsWith("/crates/") && pathname.endsWith("/download")) {
      // /crates/{crate}/{version}/download
      const match = pathname.match(/^\/crates\/([^/]+)\/([^/]+)\/download$/);
      if (!match) throw Object.assign(new Error("bad download path"), { status: 404 });
      upstreamUrl = `${upstreams.dl}/crates/${match[1]}/${match[1]}-${match[2]}.crate`;
    } else if (pathname.startsWith("/index/")) {
      upstreamUrl = `${upstreams.index}${pathname.slice("/index".length)}`;
    } else if (pathname.startsWith("/api/")) {
      upstreamUrl = `${upstreams.api}${pathname.slice("/api".length)}${url.search}`;
      asJson = true;
    } else {
      throw Object.assign(new Error(`not found: ${pathname}`), { status: 404 });
    }
    const buf = await cachedFetch(upstreamUrl, cacheKeyFor(pathname), asJson);
    res.writeHead(200, {
      "content-type": pathname.includes("/download") ? "application/octet-stream" : "application/json",
      "content-length": buf.length,
    });
    res.end(buf);
    console.log(`[mirror] ${req.method} ${pathname} -> ${buf.length}b`);
  } catch (error) {
    const status = error.status || 502;
    console.error(`[mirror] ERROR ${req.url}: ${error.message}`);
    if (!res.headersSent) res.writeHead(status, { "content-type": "text/plain" });
    res.end(error.message);
  }
});

server.listen(port, "127.0.0.1", () => {
  console.log(`crates mirror listening on http://127.0.0.1:${port} (cache: ${cacheDir})`);
});
