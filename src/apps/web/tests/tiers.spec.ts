import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique, valueBeside } from "./session";

// The approval tiers, on a screen (spec 009): from which amount a stocktake
// difference asks whom. The owner adds one from the menu, opens it, corrects
// its amount and its last step by clicking them, and removes it.
//
// The tier is set far above anything the approvals walk counts, and removed
// at the end: those walks lean on the default tier stock sows, and a tier of
// this one's in the middle of theirs would be a test changing another test.

test("the owner adds a tier, corrects it in place and removes it", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const amount = `9${unique().slice(-6)}`;
  const corrected = String(Number(amount) + 1);
  const correct = (label: string) =>
    page.getByTitle(text("detail.correct").replace("{field}", text(label)), { exact: true });

  await openEntry(page, text("approvals.nav.tiers"));
  await expect(page.getByRole("heading", { name: text("approvals.title.tiers") })).toBeVisible();
  const rows = page.getByRole("row");
  const before = await rows.count();

  // Added: what it gates, from which amount, and who decides, in order.
  await page.getByRole("button", { name: text("approvals.title.tier_form"), exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog
    .getByRole("combobox", { name: text("approvals.field.subject"), exact: true })
    .selectOption({ label: text("approvals.subject.stock.adjustment") });
  await dialog.getByLabel(text("approvals.field.from_amount")).fill(amount);
  await dialog
    .getByRole("combobox", { name: text("approvals.field.first_step"), exact: true })
    .selectOption({ label: text("approvals.step.manager") });
  await dialog
    .getByRole("combobox", { name: text("approvals.field.second_step"), exact: true })
    .selectOption({ label: text("approvals.step.owner") });
  await dialog.getByRole("button", { name: text("approvals.action.add_tier"), exact: true }).click();
  await expect(page.getByRole("heading", { name: text("approvals.title.tiers") })).toBeVisible();
  await expect(rows).toHaveCount(before + 1);

  // Its own screen, from the one row whose steps are these two.
  const steps = `${text("approvals.step.manager")}, ${text("approvals.step.owner")}`;
  await page.getByRole("row", { name: new RegExp(steps) }).click();
  await expect(page.getByRole("heading", { name: text("approvals.title.tier") })).toBeVisible();
  await expect(valueBeside(page, text("approvals.field.first_step"))).toHaveText(text("approvals.step.manager"));
  await expect(valueBeside(page, text("approvals.field.second_step"))).toHaveText(text("approvals.step.owner"));
  await expect(valueBeside(page, text("approvals.field.third_step"))).toHaveText(text("approvals.step.none"));

  // The amount, corrected by clicking it.
  await correct("approvals.field.from_amount").click();
  const box = page.getByLabel(text("approvals.field.from_amount"), { exact: true });
  await expect(box).toHaveValue(amount);
  await box.fill(corrected);
  await box.press("Enter");
  await expect(box).toHaveCount(0);
  await correct("approvals.field.from_amount").click();
  await expect(page.getByLabel(text("approvals.field.from_amount"), { exact: true })).toHaveValue(corrected);
  await page.getByLabel(text("approvals.field.from_amount"), { exact: true }).press("Escape");

  // And a third step, from the same list of roles.
  await correct("approvals.field.third_step").click();
  const third = page.getByRole("combobox", { name: text("approvals.field.third_step"), exact: true });
  await third.selectOption({ label: text("approvals.step.operator") });
  await third.press("Enter");
  await expect(valueBeside(page, text("approvals.field.third_step"))).toHaveText(text("approvals.step.operator"));

  // Removed for good, after the product asks.
  await page.getByRole("button", { name: text("approvals.action.remove_tier"), exact: true }).click();
  await page.getByRole("button", { name: text("action.yes_go_ahead") }).click();
  await expect(page.getByRole("heading", { name: text("approvals.title.tiers") })).toBeVisible();
  await expect(rows).toHaveCount(before);
});
