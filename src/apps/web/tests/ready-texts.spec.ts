import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Ready texts (spec 122), walked at a phone's width and a laptop's and
// photographed: a quote's terms written as a ready text, then inserted into a
// quote's note with the customer's name and the quote's number in it, and
// saved. The placeholders' check, a missing record and two workspaces are
// `content_templates/tests/rules.rs` and `content_walks.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a quote's terms inserted from a ready text (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const call = async (action: string, context: Record<string, unknown>) => {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
      return response.json();
    };

    // The terms, written on the ready texts' screen.
    const title = `Terms ${stamp}`;
    await menu(page, text("content_templates.nav.texts"));
    await page.getByRole("button", { name: text("content_templates.action.write"), exact: true }).click();
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("content_templates.field.title"), { exact: true }).fill(title);
    await writing
      .getByLabel(text("content_templates.field.body"), { exact: true })
      .fill("Dear {quote.partner}, quote {quote.code} holds for thirty days.");
    await writing.getByRole("button", { name: text("content_templates.action.write"), exact: true }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await fits();

    // A quote for a customer, its note filled from the terms.
    const partner = await call("partners.create", { name: `Customer ${stamp}`, kind: "customer" });
    const quote = await call("sales.create_quote", { partner: partner.id });
    await menu(page, text("sales.nav.quotes"));
    await page.getByRole("cell", { name: quote.code, exact: true }).first().click();
    await page
      .getByTitle(text("detail.correct").replace("{field}", text("sales.field.note")), { exact: true })
      .click();
    await page
      .getByRole("combobox", { name: text("ready.action.insert"), exact: true })
      .selectOption({ label: title });
    const box = page.getByLabel(text("sales.field.note"), { exact: true });
    await expect(box).toHaveValue(`Dear Customer ${stamp}, quote ${quote.code} holds for thirty days.`);
    await box.press("Control+Enter");
    await expect(page.getByText(`Dear Customer ${stamp}, quote ${quote.code} holds for thirty days.`)).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`quote-${name}.png`), fullPage: true });
  });
}
