import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn } from "./session";

// A currency's own screen (spec 013): a day's rate typed in, and the currency
// switched off and on again. The workspace's own is never switched off.

test("a rate is entered for a currency offered, and it is switched off and on", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);

  await openEntry(page, text("currency.nav.currency"));
  await expect(page.getByRole("heading", { name: text("currency.title.list") })).toBeVisible();

  // The workspace's own: offered, and nothing to switch off or rate.
  await page.getByRole("cell", { name: "TRY", exact: true }).click();
  await expect(page.getByRole("heading", { name: "TRY" })).toBeVisible();
  await expect(page.getByRole("button", { name: text("currency.action.switch_off"), exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: text("currency.action.set_rate"), exact: true })).toHaveCount(0);

  await openEntry(page, text("currency.nav.currency"));
  await page.getByRole("cell", { name: "USD", exact: true }).click();
  await expect(page.getByRole("heading", { name: "USD" })).toBeVisible();

  await page.getByRole("button", { name: text("currency.action.set_rate"), exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(text("currency.field.rate"), { exact: true }).fill("34.1234");
  await dialog.getByRole("button", { name: text("action.save"), exact: true }).click();
  await expect(page.getByRole("cell", { name: /34[.,]1234/ })).toBeVisible();

  await page.getByRole("button", { name: text("currency.action.switch_off"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("currency.in_use.false"))).toBeVisible();
  await page.getByRole("button", { name: text("currency.action.switch_on"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("currency.in_use.true"))).toBeVisible();
});

// A web address on a screen (`format = "link"`, Yerly's spec 034) is a link a
// person opens in a tab of its own, and the page it opens gets no hold on the
// panel. The suggested address is shown, never called by the server.
test("the central bank's suggested address is a link opened outside the panel", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  await openEntry(page, text("currency.nav.central_bank"));
  await expect(page.getByRole("heading", { name: text("currency.title.central_bank") }).first()).toBeVisible();
  const address = "https://www.tcmb.gov.tr/kurlar/today.xml";
  const link = page.getByRole("link", { name: address, exact: true });
  await expect(link).toHaveAttribute("href", address);
  await expect(link).toHaveAttribute("target", "_blank");
  await expect(link).toHaveAttribute("rel", "noopener noreferrer");
});
