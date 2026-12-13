import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Expenses (spec 113), walked at a phone's width and a laptop's and
// photographed: a claim written, an expense added with its receipt, another
// read from a receipt's picture by the walks' model and checked, and the claim
// submitted, which its own person may not approve. Approval by another, the
// books, sent back, every move out of turn and eight at once are
// `expense/tests/rules.rs`, `expense_walks.rs` and `just rehearse expenses`.
// The walks share one workspace, so this one never takes the model away: the
// form's absence with no model is the module's test.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** The walks' model, registered unless another walk did it first. */
async function aModel(page: Page, token: string): Promise<void> {
  const ask = (action: string, context: Record<string, unknown>) =>
    page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
  const shown = await (await ask("agents.model", {})).json();
  if (shown.model) return;
  await ask("agents.set_model", { place: "local", endpoint: "walk-model", model: "walk-model" });
  expect((await (await ask("agents.model", {})).json()).model).toBeTruthy();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a claim written, a receipt read and the claim submitted (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    await aModel(page, token);
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const state = (code: string) =>
      expect(page.getByRole("heading").getByText(text(`expense.state.${code}`))).toBeVisible();

    // A claim.
    await menu(page, text("expense.nav.mine"));
    await page.getByRole("button", { name: text("expense.action.create"), exact: true }).click();
    const writing = page.getByRole("dialog");
    const title = `Ankara visit ${stamp}`;
    await writing.getByLabel(text("expense.field.title"), { exact: true }).fill(title);
    await writing.getByLabel(text("expense.field.period"), { exact: true }).fill("2026-10");
    await writing.getByRole("button", { name: text("expense.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: /^MSR-\d{4}-\d{4,}/ })).toBeVisible();
    await state("draft");

    // An expense with its receipt.
    await page.getByRole("button", { name: text("expense.action.add_line"), exact: true }).click();
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("expense.field.day"), { exact: true }).fill("2026-10-02");
    await adding
      .getByRole("combobox", { name: text("expense.field.category"), exact: true })
      .selectOption({ label: text("expense.category.travel") });
    await adding.getByLabel(text("expense.field.gross"), { exact: true }).fill("1200");
    await adding
      .getByRole("combobox", { name: text("expense.field.vat_code"), exact: true })
      .selectOption({ label: "KDV20A" });
    await adding.getByLabel(text("expense.field.receipt")).setInputFiles("tests/fixtures/procedure.pdf");
    await adding.getByRole("button", { name: text("expense.action.add_line"), exact: true }).click();
    await expect(page.getByRole("cell", { name: text("expense.category.travel"), exact: true }).first()).toBeVisible();
    await fits();

    // Another, read from a receipt's picture by the model, for us to check.
    await page.getByRole("button", { name: text("expense.action.read_receipt"), exact: true }).click();
    const reading = page.getByRole("dialog");
    await reading.getByLabel(text("expense.field.receipt_picture")).setInputFiles("tests/fixtures/logo.png");
    await reading.getByRole("button", { name: text("expense.action.read_receipt"), exact: true }).click();
    const read = page.getByRole("row").filter({ hasText: text("expense.category.other") }).first();
    await expect(read).toBeVisible();
    await expect(read).toContainText("240");
    await page.screenshot({ path: test.info().outputPath(`claim-${name}.png`), fullPage: true });
    await read.click();
    await expect(page.getByText(text("expense.text.read"), { exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`read-${name}.png`), fullPage: true });
    // Back to the claim, and submitted.
    await page.getByRole("row").filter({ hasText: /^MSR-/ }).first().click();
    await page.getByRole("button", { name: text("expense.action.submit"), exact: true }).click();
    const confirming = page.getByRole("alertdialog");
    if (await confirming.isVisible()) {
      await confirming.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    }
    await state("submitted");
    // Its own person is not offered the approval, nor a new expense.
    await expect(page.getByRole("button", { name: text("expense.action.approve"), exact: true })).toHaveCount(0);
    await expect(page.getByRole("button", { name: text("expense.action.add_line"), exact: true })).toHaveCount(0);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`submitted-${name}.png`), fullPage: true });

    // On everybody's list, waiting.
    await menu(page, text("expense.nav.review"));
    await page.getByRole("searchbox", { name: text("list.search") }).fill(stamp);
    await expect(
      page.getByRole("row").filter({ hasText: title }).filter({ hasText: text("expense.state.submitted") }),
    ).toBeVisible();
    await fits();
  });
}
