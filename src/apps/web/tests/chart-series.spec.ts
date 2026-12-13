import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";

// The seven chart series (spec 213, 3B; acceptance of phase 3), computed from
// the token values written in src/index.css, not from a copy of them here:
//
// - every series reads at 3:1 or more on the card it is drawn on, light and
//   dark (WCAG 2.2, 1.4.11 non-text contrast);
// - every two of the seven stay apart for full colour vision and under
//   protanopia, deuteranopia and tritanopia: a chart's key matches a colour
//   to a name, so every pair counts, not only neighbours.
//
// Colour blindness is simulated at full severity with the matrices of
// Machado, Oliveira and Fernandes, "A Physiologically-based Model for
// Simulation of Color Vision Deficiency", IEEE TVCG 15(6), 2009 (severity
// 1.0), on linear sRGB. Distance is CIEDE2000 (Sharma, Wu and Dalal, "The
// CIEDE2000 color-difference formula", Color Research & Application 30(1),
// 2005) in CIELAB under D65. Floors: 10 for full colour vision and 8 under a
// colour blindness, both well past a just noticeable difference (about 1 to
// 2.3), so two small marks are told apart at a glance.
//
// Needs no server and no page: it reads a file. The tokens belong to lane 1A;
// a pair that fails here is reported to it, never fixed by moving the floor.

const FLOOR = { normal: 10, protan: 8, deutan: 8, tritan: 8 } as const;
type Vision = keyof typeof FLOOR;
type Rgb = [number, number, number];

const MACHADO: Record<Exclude<Vision, "normal">, Rgb[]> = {
  protan: [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
  ],
  deutan: [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.01182, 0.04294, 0.968881],
  ],
  tritan: [
    [1.255528, -0.076749, -0.178779],
    [-0.078411, 0.930809, 0.147602],
    [0.004733, 0.691367, 0.3039],
  ],
};

const css = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "../src/index.css"), "utf8");

/** The colour tokens one block of index.css sets, by name without `--color-xl-`. */
function tokens(opening: string): Record<string, string> {
  const start = css.indexOf(opening);
  expect(start, `index.css has ${opening}`).toBeGreaterThanOrEqual(0);
  const body = css.slice(start, css.indexOf("\n}", start));
  const found: Record<string, string> = {};
  for (const match of body.matchAll(/--color-xl-([a-z0-9-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)) {
    found[match[1]!] = match[2]!.toLowerCase();
  }
  return found;
}

const THEMES = { light: tokens("@theme static {"), dark: tokens("\n.dark {") };
const SERIES = [1, 2, 3, 4, 5, 6, 7].map((at) => `series-${at}`);

const rgb = (hex: string): Rgb => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255) as Rgb;
const linear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const luminance = (hex: string) => {
  const [r, g, b] = rgb(hex).map(linear) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};

/** CIELAB (D65) of a colour as a person with `vision` sees it. */
function lab(hex: string, vision: Vision): Rgb {
  let flat = rgb(hex).map(linear) as Rgb;
  if (vision !== "normal") {
    const matrix = MACHADO[vision];
    flat = matrix.map((row) => Math.min(1, Math.max(0, row[0] * flat[0] + row[1] * flat[1] + row[2] * flat[2]))) as Rgb;
  }
  const [r, g, b] = flat;
  const x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
  const y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b;
  const z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / 1.08883;
  const f = (t: number) => (t > 216 / 24389 ? Math.cbrt(t) : (24389 / 27 * t + 16) / 116);
  return [116 * f(y) - 16, 500 * (f(x) - f(y)), 200 * (f(y) - f(z))];
}

/** CIEDE2000, with kL = kC = kH = 1 (Sharma, Wu and Dalal 2005). */
function ciede2000([l1, a1, b1]: Rgb, [l2, a2, b2]: Rgb): number {
  const rad = Math.PI / 180;
  const c1 = Math.hypot(a1, b1);
  const c2 = Math.hypot(a2, b2);
  const cMean = (c1 + c2) / 2;
  const g = 0.5 * (1 - Math.sqrt(cMean ** 7 / (cMean ** 7 + 25 ** 7)));
  const a1p = (1 + g) * a1;
  const a2p = (1 + g) * a2;
  const c1p = Math.hypot(a1p, b1);
  const c2p = Math.hypot(a2p, b2);
  const hue = (b: number, a: number) => (b === 0 && a === 0 ? 0 : (Math.atan2(b, a) / rad + 360) % 360);
  const h1p = hue(b1, a1p);
  const h2p = hue(b2, a2p);
  const dLp = l2 - l1;
  const dCp = c2p - c1p;
  let dhp = 0;
  if (c1p * c2p !== 0) {
    dhp = h2p - h1p;
    if (dhp > 180) dhp -= 360;
    else if (dhp < -180) dhp += 360;
  }
  const dHp = 2 * Math.sqrt(c1p * c2p) * Math.sin((dhp / 2) * rad);
  const lMean = (l1 + l2) / 2;
  const cpMean = (c1p + c2p) / 2;
  let hpMean = h1p + h2p;
  if (c1p * c2p !== 0) {
    if (Math.abs(h1p - h2p) <= 180) hpMean = (h1p + h2p) / 2;
    else hpMean = h1p + h2p < 360 ? (h1p + h2p + 360) / 2 : (h1p + h2p - 360) / 2;
  }
  const t =
    1 -
    0.17 * Math.cos((hpMean - 30) * rad) +
    0.24 * Math.cos(2 * hpMean * rad) +
    0.32 * Math.cos((3 * hpMean + 6) * rad) -
    0.2 * Math.cos((4 * hpMean - 63) * rad);
  const dTheta = 30 * Math.exp(-(((hpMean - 275) / 25) ** 2));
  const rc = 2 * Math.sqrt(cpMean ** 7 / (cpMean ** 7 + 25 ** 7));
  const sl = 1 + (0.015 * (lMean - 50) ** 2) / Math.sqrt(20 + (lMean - 50) ** 2);
  const sc = 1 + 0.045 * cpMean;
  const sh = 1 + 0.015 * cpMean * t;
  const rt = -Math.sin(2 * dTheta * rad) * rc;
  return Math.sqrt((dLp / sl) ** 2 + (dCp / sc) ** 2 + (dHp / sh) ** 2 + rt * (dCp / sc) * (dHp / sh));
}

test("the formula matches Sharma, Wu and Dalal's published pairs", () => {
  // Pairs 1, 7 and 17 of the paper's table 1, to its four places.
  expect(ciede2000([50, 2.6772, -79.7751], [50, 0, -82.7485])).toBeCloseTo(2.0425, 4);
  expect(ciede2000([50, 0, 0], [50, -1, 2])).toBeCloseTo(2.3669, 4);
  expect(ciede2000([50, 2.5, 0], [73, 25, -18])).toBeCloseTo(27.1492, 4);
});

for (const [theme, colour] of Object.entries(THEMES)) {
  test(`every series reads at 3:1 on a card, ${theme}`, () => {
    const card = colour.card;
    expect(card, `--color-xl-card in the ${theme} block`).toBeDefined();
    for (const name of SERIES) expect(colour[name], `--color-xl-${name} in the ${theme} block`).toBeDefined();
    const under = SERIES.map((name) => [name, contrast(colour[name]!, card!)] as const)
      .filter(([, ratio]) => !(ratio >= 3))
      .map(([name, ratio]) => `${name} ${colour[name]} on card ${card}: ${ratio.toFixed(2)}:1`);
    expect(under, `${theme}: a series under 3:1 on the card`).toEqual([]);
  });

  test(`the seven series are told apart, ${theme}, under three colour blindnesses`, () => {
    const close: string[] = [];
    for (const vision of Object.keys(FLOOR) as Vision[]) {
      for (let one = 0; one < SERIES.length; one += 1) {
        for (let other = one + 1; other < SERIES.length; other += 1) {
          const [a, b] = [colour[SERIES[one]!]!, colour[SERIES[other]!]!];
          const distance = ciede2000(lab(a, vision), lab(b, vision));
          if (!(distance >= FLOOR[vision])) {
            close.push(`${SERIES[one]} ${a} and ${SERIES[other]} ${b}, ${vision}: ${distance.toFixed(1)} < ${FLOOR[vision]}`);
          }
        }
      }
    }
    expect(close, `${theme}: pairs closer than the floor`).toEqual([]);
  });
}
