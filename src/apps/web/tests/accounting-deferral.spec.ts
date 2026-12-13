import { expect, test, type Locator, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// The form is unnamed. Scope from the submit button's own form: a filter
// whose inner locator starts at main looks for main inside the form.
function formOf(screen: Locator, buttonName: string): Locator {
  return screen
    .getByRole("button", { name: buttonName, exact: true })
    .locator("xpath=ancestor::form[1]");
}

// The deferrals screen (spec 196): one income line spread over months, then
// the months that have arrived are posted. The browser cannot be launched
// from this sandbox; the same rules are `accounting/tests/deferral.rs`.

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

test("a line is spread over months and the arrived months are posted", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  const text = await labels(page);
  const description = `Spread ${unique()}`;
  await menu(page, text("accounting.nav.deferrals"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { name: text("accounting.title.deferrals"), level: 1, exact: true }),
  ).toBeVisible();

  const add = formOf(screen, text("accounting.action.add_deferral"));
  await add
    .getByRole("combobox", { name: text("accounting.field.kind"), exact: true })
    .selectOption({ label: text("accounting.deferral_kind.revenue") });
  await add.getByLabel(text("accounting.field.account"), { exact: true }).fill("600");
  await add.getByLabel(text("accounting.field.amount"), { exact: true }).fill("300");
  await add.getByLabel(text("accounting.field.start"), { exact: true }).fill("2026-01");
  await add.getByLabel(text("accounting.field.months"), { exact: true }).fill("3");
  await add.getByLabel(text("accounting.field.description"), { exact: true }).fill(description);
  await add.getByRole("button", { name: text("accounting.action.add_deferral"), exact: true }).click();
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
  await expect(screen.getByRole("row").filter({ hasText: description })).toBeVisible();

  const recognize = formOf(screen, text("accounting.action.recognize_deferrals"));
  await recognize.getByLabel(text("accounting.field.day"), { exact: true }).fill("2026-01-31");
  await recognize
    .getByRole("button", { name: text("accounting.action.recognize_deferrals"), exact: true })
    .click();
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
  await expect(
    screen.getByRole("heading", { name: text("accounting.title.deferrals"), level: 1, exact: true }),
  ).toBeVisible();
});
