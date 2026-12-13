/** A company switch that throws, or comes back lost, puts the select back. */
import { readFileSync } from "node:fs";

const { switchedCompany } = await import("../src/switch_company.ts");

const thrown = await switchedCompany("b", "a", async () => {
  throw new Error("lost");
});
if (thrown.current !== "a" || thrown.switched) {
  throw new Error(`a throw left the select on ${JSON.stringify(thrown)}`);
}

const refused = await switchedCompany("b", "a", async () => ({ ok: false }));
if (refused.current !== "a" || refused.switched) {
  throw new Error(`a refusal left the select on ${JSON.stringify(refused)}`);
}

let sent = 0;
const same = await switchedCompany("a", "a", async () => {
  sent += 1;
  return { ok: true };
});
if (sent !== 0 || same.switched || same.current !== "a") {
  throw new Error("the company already showing was sent again");
}

const blank = await switchedCompany("", "a", async () => {
  sent += 1;
  return { ok: true };
});
if (sent !== 0 || blank.current !== "a") throw new Error("an empty choice was sent");

const moved = await switchedCompany("b", "a", async () => ({ ok: true }));
if (moved.current !== "b" || !moved.switched) {
  throw new Error(`a successful switch did not move: ${JSON.stringify(moved)}`);
}

const text = readFileSync(new URL("../src/company.tsx", import.meta.url), "utf8");
if (!text.includes("switchedCompany(")) throw new Error("choose does not use the switch");

console.log("a company switch that throws, or comes back lost, puts the select back");
