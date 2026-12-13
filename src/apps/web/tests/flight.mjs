/** A second press while a write is in flight does not start a second write. */
import { readdirSync, readFileSync } from "node:fs";

const { flightGuard } = await import("../src/flight.ts");

const once = flightGuard();
let started = 0;
let release;
const gate = new Promise((resolve) => {
  release = resolve;
});
const first = once(async () => {
  started += 1;
  await gate;
  return "first";
});
const second = once(async () => {
  started += 1;
  return "second";
});
if (second !== null) throw new Error("a second press was sent");
if (started !== 1) throw new Error(`both presses started (${started})`);
release();
if ((await first) !== "first") throw new Error("the first press did not finish");
const third = once(async () => {
  started += 1;
  return "third";
});
if (third === null) throw new Error("a press after the first settled was ignored");
if ((await third) !== "third") throw new Error("the later press did not finish");
if (started !== 2) throw new Error(`a settled guard still blocked a press (${started})`);

const src = new URL("../src/", import.meta.url);
const components = new URL("components/", src);
// The drawing layer: renderer.tsx and the components split out of it (spec 213, 1D).
const text = [
  readFileSync(new URL("renderer.tsx", src), "utf8"),
  ...readdirSync(components).map((name) => readFileSync(new URL(name, components), "utf8")),
].join("\n");
const uses = text.split("flightGuard()").length - 1;
if (uses < 3) {
  throw new Error(`Button, Form and Wizard each need a guard, found ${uses}`);
}

console.log("a second press while a write is in flight does not start a second write");
