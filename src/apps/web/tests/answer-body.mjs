/** A write whose body is not JSON is `shell.failed`, and a JSON null is still an answer. */
import { readFileSync } from "node:fs";

const { askedBody } = await import("../src/protocol.ts");

const html = await askedBody(async () => ({
  ok: false,
  status: 502,
  json: async () => {
    throw new SyntaxError("<html>");
  },
}));
if (!("failed" in html) || html.failed !== "shell.failed") {
  throw new Error(`an HTML body was not shell.failed: ${JSON.stringify(html)}`);
}

const down = await askedBody(async () => {
  throw new Error("aborted");
});
if (!("failed" in down) || down.failed !== "shell.failed") {
  throw new Error(`a lost response was not shell.failed: ${JSON.stringify(down)}`);
}

const page = await askedBody(async () => ({
  ok: true,
  status: 200,
  json: async () => [{ type: "begin" }],
}));
if (!("body" in page) || !Array.isArray(page.body)) throw new Error("a JSON page was dropped");

const empty = await askedBody(async () => ({
  ok: true,
  status: 200,
  json: async () => null,
}));
if (!("body" in empty) || empty.body !== null) throw new Error("a JSON null was treated as a failure");

const text = readFileSync(new URL("../src/surface.tsx", import.meta.url), "utf8");
if (!text.includes("askedBody(")) throw new Error("dispatch still assumes the body is JSON");

console.log("a write whose body is not JSON is shell.failed");
