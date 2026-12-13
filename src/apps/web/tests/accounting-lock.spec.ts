import { expect, test, type Locator, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, revealEntry, signIn, unique } from "./session";

// The form is unnamed, so the tree has no form role. The button's own form
// is the scope: a filter whose inner locator starts at main never matches.
function formOf(screen: Locator, buttonName: string): Locator {
  return screen
    .getByRole("button", { name: buttonName, exact: true })
    .locator("xpath=ancestor::form[1]");
}

// The months screen (spec 196): the owner grants one person a lock exception,
// and the journal seal of the general journal is checked. A closed month is
// not used here, so another walk can still post.

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

test("the owner grants a lock exception and checks the journal seal", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  const text = await labels(page);
  const reason = `Lock ${unique()}`;
  await menu(page, text("accounting.nav.periods"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { name: text("accounting.title.periods"), level: 1, exact: true }),
  ).toBeVisible();

  const grant = formOf(screen, text("accounting.action.grant_exception"));
  await grant.getByLabel(text("accounting.field.period"), { exact: true }).fill("2099-12");
  await grant.getByLabel(text("accounting.field.person"), { exact: true }).fill(DEVELOPER_EMAIL);
  await grant.getByLabel(text("accounting.field.until"), { exact: true }).fill("2099-12-31");
  await grant.getByLabel(text("accounting.field.reason"), { exact: true }).fill(reason);
  await grant.getByRole("button", { name: text("accounting.action.grant_exception"), exact: true }).click();
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
  await expect(screen.getByRole("row").filter({ hasText: reason })).toBeVisible();

  const seal = formOf(screen, text("accounting.action.check_seal"));
  await seal.getByLabel(text("accounting.field.journal"), { exact: true }).fill("general");
  await seal.getByRole("button", { name: text("accounting.action.check_seal"), exact: true }).click();
  await expect(
    screen.getByRole("heading", { name: text("accounting.title.periods"), level: 1, exact: true }),
  ).toBeVisible();
});
