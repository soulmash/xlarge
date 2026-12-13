import { expect, test, type Page } from "@playwright/test";
import { pickLanguage, signIn, unique } from "./session";

// Three panels and the first-invoice guide (spec 150, C and D). The company's
// model is the in-process stand-in, so this walk never calls a provider. The
// runs share one workspace and one developer with the blind-mode walk, so
// this file lives in that project and puts the walks' model back before it ends.

test.describe.configure({ mode: "serial" });

/** Digits become letters, so a display name is not also a long number. */
function letters(stamp: string): string {
  return stamp.replace(/\d/g, (digit) => "abcdefghij"[Number(digit)] ?? "x");
}

/** The chip's own words, up to the screen it names. */
function chipPrefix(template: string): string {
  const cut = template.indexOf("{");
  return (cut === -1 ? template : template.slice(0, cut)).trim();
}

// turkish-on-purpose: the three-panel sentence spec 150 names, and teklifler is the fourth.
function panelsAsk(lang: string, name: string, fourth: boolean): string {
  if (lang === "tr") {
    return fourth
      ? `${name}'ın kartını, faturalarını, açık siparişlerini ve tekliflerini aç`
      : `${name}'ın kartını, faturalarını ve açık siparişlerini aç`;
  }
  return fourth
    ? `open the card, the invoices, the open orders and the quotes of ${name}`
    : `open the card, the invoices and the open orders of ${name}`;
}

// turkish-on-purpose: the guide sentence spec 150 names, including the dotted capital I.
function guideAsk(lang: string): string {
  if (lang === "tr") return "İlk faturamı nasıl keserim";
  return "how do I issue my first invoice";
}

async function speak(page: Page, lang: string): Promise<(code: string) => string> {
  const response = await page.request.get(`/api/v1/i18n/${lang}`);
  const raw = await response.text();
  expect(response.ok(), raw).toBeTruthy();
  const words = JSON.parse(raw) as Record<string, string>;
  return (code) => {
    const found = words[code];
    if (found === undefined) throw new Error(`the dictionary has no text for ${code}`);
    return found;
  };
}

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown> = {},
): Promise<Record<string, unknown>> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  const raw = await response.text();
  expect(response.ok(), `${action}: ${raw}`).toBeTruthy();
  return JSON.parse(raw) as Record<string, unknown>;
}

/** Take the workspace model away, so the company's stand-in answers. */
async function companyOn(page: Page, token: string): Promise<void> {
  const shown = await call(page, token, "agents.model");
  if (shown.model) await call(page, token, "agents.remove_model");
  await call(page, token, "agents.lend", { rights: "agents.reading" });
}

async function restore(page: Page, token: string): Promise<void> {
  const shown = await call(page, token, "agents.model");
  if (shown.model) return;
  await call(page, token, "agents.set_model", {
    place: "local",
    endpoint: "walk-model",
    model: "walk-model",
  });
}

function watchActions(page: Page): { count: (action: string) => number } {
  const counts = new Map<string, number>();
  page.on("request", (request) => {
    if (request.method() !== "POST" || !request.url().endsWith("/api/v1/action")) return;
    try {
      const body = request.postDataJSON() as { action?: unknown } | null;
      const action = body?.action;
      const name =
        typeof action === "string"
          ? action
          : action && typeof action === "object" && typeof (action as { name?: unknown }).name === "string"
            ? (action as { name: string }).name
            : null;
      if (name) counts.set(name, (counts.get(name) ?? 0) + 1);
    } catch {
      // A body that is not JSON is not an action.
    }
  });
  return { count: (action) => counts.get(action) ?? 0 };
}

type Row = { id?: string; version?: number };

/** A confirmed order needs a line. The draft is left unconfirmed. */
async function orderFor(
  page: Page,
  token: string,
  partner: string,
  sku: string,
  confirm: boolean,
): Promise<void> {
  const order = (await call(page, token, "sales.create_order", { partner })) as Row;
  if (!order.id) throw new Error("the order has no id");
  await call(page, token, "sales.add_order_line", {
    id: order.id,
    product: sku,
    qty: "1",
    unitPrice: "10",
    vatCode: "KDV20",
  });
  if (!confirm) return;
  const now = (await call(page, token, "sales.order", { id: order.id })) as Row;
  if (!now.id || now.version === undefined) throw new Error("the order has no version");
  await call(page, token, "sales.confirm_order", { id: now.id, version: now.version });
}

async function ask(page: Page, text: (code: string) => string, sentence: string): Promise<void> {
  const bubble = page.getByRole("dialog", { name: text("helper.title") });
  if (!(await bubble.isVisible())) {
    await page.getByRole("button", { name: text("helper.open"), exact: true }).click();
  }
  await bubble.getByRole("textbox", { name: text("helper.ask") }).fill(sentence);
  await bubble.getByRole("button", { name: text("agents.action.ask"), exact: true }).click();
}

/** The bubble covers the screen on a phone, and a dialog covers its close
 *  button. The button itself still closes it. */
async function closeBubble(page: Page, text: (code: string) => string): Promise<void> {
  const bubble = page.getByRole("dialog", { name: text("helper.title") });
  if (!(await bubble.count())) return;
  await bubble
    .getByRole("button", { name: text("helper.close"), exact: true })
    .evaluate((button: HTMLButtonElement) => button.click());
  await expect(bubble).toBeHidden();
}

function panelTitle(page: Page, index: number) {
  return page.locator(`[data-panel="${index}"] span`).first();
}

for (const lang of ["tr", "en"] as const) {
  for (const [width, height, size] of [
    [390, 844, "phone"],
    [1440, 900, "desk"],
  ] as const) {
    test(`three panels sit side by side at ${width} and as tabs in ${lang} (${size})`, async ({ page }) => {
      test.setTimeout(180_000);
      await page.setViewportSize({ width, height });
      let token = "";
      try {
        token = await signIn(page);
        const door = await speak(page, "tr");
        await pickLanguage(page, lang, door("shell.settings"));
        const text = await speak(page, lang);
        await expect(page.getByRole("button", { name: text("helper.open"), exact: true })).toBeVisible({
          timeout: 15_000,
        });
        const before = (await page.getByRole("heading", { level: 1 }).first().textContent()) ?? "";
        await companyOn(page, token);

        const mark = letters(unique());
        const named = `Quill${mark}`;
        const other = `Lantern${mark}`;
        const sku = `PANEL${mark}`;
        const customer = await call(page, token, "partners.create", { name: named, kind: "customer" });
        const someone = await call(page, token, "partners.create", { name: other, kind: "customer" });
        const customerId = String(customer.id);
        const otherId = String(someone.id);
        await call(page, token, "products.create", { sku, name: "Panel kit", unit: "KG" });
        await call(page, token, "stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "5" });
        await orderFor(page, token, customerId, sku, false);
        await orderFor(page, token, customerId, sku, true);
        await orderFor(page, token, otherId, sku, true);
        await call(page, token, "invoice.create", { partner: customerId });
        await call(page, token, "invoice.create", { partner: otherId });

        await ask(page, text, panelsAsk(lang, named, false));
        const panels = page.locator("[data-open-panels='true']");
        await expect(panels).toBeVisible({ timeout: 45_000 });
        await closeBubble(page, text);
        const chip = page.locator("[data-open-chip='true']");
        await expect(chip).toContainText(chipPrefix(text("helper.opened_panels")));
        await expect(chip).toContainText(text("partners.title.partner"));
        await expect(chip).toContainText(text("invoice.title.invoices"));
        await expect(chip).toContainText(text("sales.title.orders"));
        await expect(page.locator("[data-panel]")).toHaveCount(3);

        const orders = page.locator("[data-panel='2']");
        const invoices = page.locator("[data-panel='1']");
        const card = page.locator("[data-panel='0']");
        const show = async (index: number): Promise<void> => {
          if (width >= 1440) return;
          await page.locator(`[data-panel-tab="${index}"]`).click();
        };
        if (width >= 1440) {
          await expect(panels.getByRole("tablist")).toBeHidden();
          const boxes = [];
          for (const index of [0, 1, 2]) {
            const box = await page.locator(`[data-panel="${index}"]`).boundingBox();
            expect(box, `panel ${index}`).toBeTruthy();
            boxes.push(box!);
          }
          const left = boxes[0]!;
          const middle = boxes[1]!;
          const right = boxes[2]!;
          expect(left.x + left.width - 1).toBeLessThanOrEqual(middle.x + 2);
          expect(middle.x + middle.width - 1).toBeLessThanOrEqual(right.x + 2);
          expect(Math.abs(left.y - middle.y)).toBeLessThan(4);
          expect(Math.abs(middle.y - right.y)).toBeLessThan(4);
        } else {
          await expect(panels.getByRole("tablist")).toBeVisible();
          for (const index of [0, 1, 2]) {
            await show(index);
            await expect(page.locator(`[data-panel="${index}"]`)).toBeVisible();
            for (const otherIndex of [0, 1, 2]) {
              if (otherIndex !== index) {
                await expect(page.locator(`[data-panel="${otherIndex}"]`)).toBeHidden();
              }
            }
          }
        }

        await show(0);
        await expect(card.getByText(named, { exact: true }).first()).toBeVisible();
        await expect(card.getByText(other, { exact: true })).toHaveCount(0);
        await show(1);
        await expect(invoices.getByRole("cell", { name: named, exact: true })).toBeVisible();
        await expect(invoices.getByRole("cell", { name: other, exact: true })).toHaveCount(0);
        await show(2);
        await expect(orders.getByRole("cell", { name: named, exact: true })).toBeVisible();
        await expect(orders.getByRole("cell", { name: other, exact: true })).toHaveCount(0);
        await expect(orders.getByRole("cell", { name: text("sales.order_state.confirmed"), exact: true })).toBeVisible();
        await expect(orders.getByRole("cell", { name: text("sales.order_state.draft"), exact: true })).toHaveCount(0);

        const first = (await panelTitle(page, 0).textContent())?.trim() ?? "";
        const second = (await panelTitle(page, 1).textContent())?.trim() ?? "";
        await show(0);
        await page.locator("[data-panel-later='0']").focus();
        await page.keyboard.press("Enter");
        await expect(panelTitle(page, 0)).toHaveText(second);
        await expect(panelTitle(page, 1)).toHaveText(first);
        await show(2);
        await page.locator("[data-panel-close='2']").focus();
        await page.keyboard.press("Enter");
        await expect(page.locator("[data-panel]")).toHaveCount(2);

        await chip.getByRole("button", { name: text("helper.undo"), exact: true }).click();
        await expect(panels).toHaveCount(0);
        await expect(page.getByRole("heading", { level: 1 }).first()).toHaveText(before);

        await ask(page, text, panelsAsk(lang, named, true));
        await expect(panels).toBeVisible({ timeout: 45_000 });
        await closeBubble(page, text);
        await expect(page.locator("[data-panel]")).toHaveCount(3);
        await expect(panels.getByText(text("sales.title.quotes"), { exact: true })).toHaveCount(0);
        await expect(chip).toContainText(text("sales.title.orders"));
        await chip.getByRole("button", { name: text("helper.undo"), exact: true }).click();
        await expect(panels).toHaveCount(0);
      } finally {
        if (token) await restore(page, token);
      }
    });
  }
}

for (const lang of ["tr", "en"] as const) {
  for (const [width, height, size] of [
    [390, 844, "phone"],
    [1440, 900, "desk"],
  ] as const) {
    test(`the first invoice guide's Next and Back walk five steps at ${width} in ${lang} (${size})`, async ({
      page,
    }) => {
      test.setTimeout(180_000);
      await page.setViewportSize({ width, height });
      const seen = watchActions(page);
      let token = "";
      try {
        token = await signIn(page);
        const door = await speak(page, "tr");
        await pickLanguage(page, lang, door("shell.settings"));
        const text = await speak(page, lang);
        await expect(page.getByRole("button", { name: text("helper.open"), exact: true })).toBeVisible({
          timeout: 15_000,
        });
        const before = (await page.getByRole("heading", { level: 1 }).first().textContent()) ?? "";
        await companyOn(page, token);
        const mark = letters(unique());
        const named = `Quill${mark}`;
        await call(page, token, "partners.create", { name: named, kind: "customer" });

        const asks = seen.count("agents.ask");
        await ask(page, text, guideAsk(lang));
        const step = page.locator("[data-guide-step]");
        await expect(step).toHaveAttribute("data-guide-step", "1/5", { timeout: 45_000 });
        await closeBubble(page, text);
        expect(seen.count("agents.ask")).toBe(asks + 1);
        await expect(page.locator("[data-open-panels='true']")).toHaveCount(0);

        const chip = page.locator("[data-open-chip='true']");
        await expect(chip).toContainText(chipPrefix(text("helper.opened_guide")));
        await expect(chip).toContainText(text("invoice.guide.first"));
        await expect(chip).toContainText("1/5");
        const ring = (id: string) => page.locator(`[data-component="${id}"][data-highlight="true"]`);
        await expect(ring("new")).toBeVisible();
        await expect(page.getByRole("dialog", { name: text("invoice.action.new") })).toBeVisible();
        await expect(page.locator("[data-guide-back='true']")).toBeDisabled();
        await expect(step).toContainText(text("invoice.guide.first.1"));

        await page.locator("[data-guide-next='true']").click();
        await expect(step).toHaveAttribute("data-guide-step", "2/5");
        await expect(ring("partner")).toBeVisible();
        await expect(step).toContainText(text("invoice.guide.first.2"));
        expect(seen.count("agents.ask")).toBe(asks + 1);
        expect(seen.count("invoice.issue")).toBe(0);

        // Step 3 needs the draft. Next waits, and does not ask the model.
        await page.locator("[data-guide-next='true']").click();
        await expect(step).toHaveAttribute("data-guide-step", "2/5");
        await expect(step).toContainText(text("helper.guide_save_first"));
        expect(seen.count("agents.ask")).toBe(asks + 1);
        expect(seen.count("invoice.issue")).toBe(0);

        const starting = page.getByRole("dialog", { name: text("invoice.action.new") });
        await starting.getByRole("combobox", { name: text("invoice.field.customer") }).selectOption({ label: named });
        await starting.getByLabel(text("invoice.field.payment_days"), { exact: true }).fill("30");
        await starting.getByRole("button", { name: text("invoice.action.new"), exact: true }).click();
        await expect(page.getByRole("heading", { name: named })).toBeVisible({ timeout: 15_000 });

        for (const [at, id, sentence] of [
          [3, "add_line", "invoice.guide.first.3"],
          [4, "unit_price", "invoice.guide.first.4"],
          [5, "issue", "invoice.guide.first.5"],
        ] as const) {
          await page.locator("[data-guide-next='true']").click();
          await expect(step).toHaveAttribute("data-guide-step", `${at}/5`);
          await expect(ring(id)).toBeVisible();
          await expect(step).toContainText(text(sentence));
          expect(seen.count("agents.ask")).toBe(asks + 1);
          expect(seen.count("invoice.issue")).toBe(0);
        }
        await expect(page.getByRole("button", { name: text("invoice.action.issue"), exact: true })).toBeVisible();
        await expect(page.locator("[data-guide-next='true']")).toBeDisabled();

        await page.locator("[data-guide-back='true']").click();
        await expect(step).toHaveAttribute("data-guide-step", "4/5");
        await expect(ring("unit_price")).toBeVisible();
        expect(seen.count("agents.ask")).toBe(asks + 1);
        expect(seen.count("invoice.issue")).toBe(0);
        await expect(page.getByRole("alertdialog")).toHaveCount(0);
        // On a phone the guide is one screen, never the panels.
        if (width < 1024) await expect(page.locator("[data-open-panels='true']")).toHaveCount(0);

        await chip.getByRole("button", { name: text("helper.undo"), exact: true }).click();
        await expect(step).toHaveCount(0);
        await expect(chip).toHaveCount(0);
        await expect(page.getByRole("heading", { level: 1 }).first()).toHaveText(before);
        expect(seen.count("agents.ask")).toBe(asks + 1);
        expect(seen.count("invoice.issue")).toBe(0);
      } finally {
        if (token) await restore(page, token);
      }
    });
  }
}

test("a guide closes open panels and undo brings them back", async ({ page }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  let token = "";
  try {
    token = await signIn(page);
    const text = await speak(page, "tr");
    await expect(page.getByRole("button", { name: text("helper.open"), exact: true })).toBeVisible({
      timeout: 15_000,
    });
    await companyOn(page, token);
    const named = `Quill${letters(unique())}`;
    await call(page, token, "partners.create", { name: named, kind: "customer" });

    await ask(page, text, panelsAsk("tr", named, false));
    const panels = page.locator("[data-open-panels='true']");
    await expect(panels).toBeVisible({ timeout: 45_000 });
    await expect(page.locator("[data-panel]")).toHaveCount(3);
    await closeBubble(page, text);

    await ask(page, text, guideAsk("tr"));
    await expect(page.locator("[data-guide-step]")).toHaveAttribute("data-guide-step", "1/5", { timeout: 45_000 });
    await closeBubble(page, text);
    await expect(panels).toHaveCount(0);
    await page.locator("[data-open-chip='true']").getByRole("button", { name: text("helper.undo"), exact: true }).click();
    await expect(page.locator("[data-guide-step]")).toHaveCount(0);
    await expect(page.locator("[data-panel]")).toHaveCount(3);
    await expect(panels).toBeVisible();
  } finally {
    if (token) await restore(page, token);
  }
});
