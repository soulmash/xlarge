/** A label that arrives after the model's words still replaces the raw code. */
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const require = createRequire(new URL("../package.json", import.meta.url));
const { createRoot, createSignal, flush } = await import(
  pathToFileURL(require.resolve("solid-js")).href
);
const { wordLabel } = await import("../src/helper_words.ts");

const result = createRoot(() => {
  const [labels, setLabels] = createSignal(null);
  const label = wordLabel("@r1", labels);
  flush();
  if (label() !== undefined) throw new Error("no label has arrived yet");
  setLabels({ "@r1": { kind: "record", name: "Acme" } });
  flush();
  const found = label();
  if (found?.kind !== "record" || found.name !== "Acme") {
    throw new Error(`the label did not replace @r1: ${JSON.stringify(found)}`);
  }
  return "ok";
});

if (result !== "ok") throw new Error("the root did not finish");
console.log("a label that arrives after the words replaces the raw code");
