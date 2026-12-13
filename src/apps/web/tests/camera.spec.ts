import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn } from "./session";

// The phone's camera (spec 131), walked at a phone's width and a laptop's and
// photographed: a box that takes a code opens the camera, reads a barcode
// off it, fills the box as if it had been typed and submits nothing; typing
// still types. The camera is a fake one showing an EAN-13 barcode drawn here.
// On the phone the browser's own reader is taken away, as an iPhone has
// none, so the reader compiled into the client is the one that reads it.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** Twelve digits and their check digit. */
function ean13(twelve: string): string {
  const sum = [...twelve].reduce((total, digit, at) => total + Number(digit) * (at % 2 === 0 ? 1 : 3), 0);
  return twelve + String((10 - (sum % 10)) % 10);
}

/** A camera that shows one barcode, in place of the device's. */
async function aFakeCamera(page: Page, code: string, nativeReader: boolean): Promise<void> {
  await page.addInitScript(
    ({ code, nativeReader }) => {
      if (!nativeReader) delete (globalThis as { BarcodeDetector?: unknown }).BarcodeDetector;
      const L = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
      const R = ["1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000", "1000100", "1001000", "1110100"];
      const G = R.map((bits) => [...bits].reverse().join(""));
      const PARITY = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];
      const digits = [...code].map(Number);
      const parity = PARITY[digits[0] ?? 0] ?? "LLLLLL";
      let bits = "101";
      for (let at = 1; at <= 6; at++) bits += (parity[at - 1] === "L" ? L : G)[digits[at] ?? 0];
      bits += "01010";
      for (let at = 7; at <= 12; at++) bits += R[digits[at] ?? 0];
      bits += "101";
      const unit = 4;
      const canvas = document.createElement("canvas");
      canvas.width = bits.length * unit + 80;
      canvas.height = 200;
      const draw = () => {
        const pen = canvas.getContext("2d");
        if (!pen) return;
        pen.fillStyle = "#fff";
        pen.fillRect(0, 0, canvas.width, canvas.height);
        pen.fillStyle = "#000";
        [...bits].forEach((bit, at) => {
          if (bit === "1") pen.fillRect(40 + at * unit, 20, unit, 160);
        });
      };
      draw();
      setInterval(draw, 100);
      const stream = canvas.captureStream(10);
      Object.defineProperty(navigator, "mediaDevices", {
        configurable: true,
        value: { getUserMedia: async () => stream },
      });
    },
    { code, nativeReader },
  );
}

for (const [width, height, name, nativeReader] of [
  [390, 844, "phone", false],
  [1280, 800, "desktop", true],
] as const) {
  test(`a code read with the camera fills its box and typing still types (${name})`, async ({ page }) => {
    test.setTimeout(120_000);
    const code = ean13(name === "phone" ? "869012345678" : "869098765432");
    await aFakeCamera(page, code, nativeReader);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    await menu(page, text("stock.nav.issue"));
    const box = page.getByLabel(text("stock.field.lot"), { exact: true });
    await expect(box).toBeVisible();
    await page.getByRole("button", { name: text("shell.action.scan"), exact: true }).click();
    await expect(page.getByText(text("shell.text.scan"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`camera-${name}.png`), fullPage: true });
    // Read, put in the box, and the camera closed; nothing was sent, so the
    // form is still there to be sent.
    await expect(box).toHaveValue(code, { timeout: 30_000 });
    await expect(page.getByText(text("shell.text.scan"))).toBeHidden();
    await fits();
    // Typing still types.
    await box.fill("LOT-TYPED");
    await expect(box).toHaveValue("LOT-TYPED");
  });
}
