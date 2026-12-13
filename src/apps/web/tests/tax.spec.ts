import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique, valueBeside } from "./session";

// The tax rates (spec 013): the Turkish set there on the first day, a new rate
// added from the list's form, its name corrected by clicking it, and the rate
// put away and brought back — never deleted, because documents were priced
// with it.
//
// The expected text is never written here: every label comes from the
// dictionary the server sends.

test("the VAT rates are there on day one, and a rate is added, renamed, put away and brought back", async ({
  page,
}) => {
  await signIn(page);
  const text = await labels(page);
  const code = `T${unique()}`.slice(0, 16).toUpperCase();

  await openEntry(page, text("tax.nav.tax"));
  await expect(page.getByRole("heading", { name: text("tax.title.list") })).toBeVisible();
  await expect(page.getByRole("cell", { name: "KDV20", exact: true })).toBeVisible();
  await expect(page.getByRole("cell", { name: "KDV20A", exact: true })).toBeVisible();

  // Added from its form.
  await page.getByRole("button", { name: text("tax.action.create") }).click();
  await page.getByLabel(text("tax.field.code")).fill(code);
  await page.getByLabel(text("tax.field.name")).fill(`Rate ${code}`);
  await page.getByLabel(text("tax.field.rate")).fill("18");
  await page.getByRole("button", { name: text("action.save") }).click();
  await expect(page.getByRole("heading", { name: text("tax.title.list") })).toBeVisible();

  await page.getByPlaceholder(text("list.search")).fill(code);
  await page.getByRole("cell", { name: code, exact: true }).click();
  await expect(page.getByRole("heading", { name: code })).toBeVisible();
  await expect(valueBeside(page, text("tax.field.side"))).toHaveText(text("tax.side.sale"));

  // Its name, corrected by clicking it; its per cent is only read.
  const renamed = `Rate ${code} until 2023`;
  await page
    .getByTitle(text("detail.correct").replace("{field}", text("tax.field.name")), { exact: true })
    .click();
  const box = page.getByLabel(text("tax.field.name"), { exact: true });
  await box.fill(renamed);
  await box.press("Enter");
  await expect(valueBeside(page, text("tax.field.name"))).toHaveText(renamed);
  await expect(
    page.getByTitle(text("detail.correct").replace("{field}", text("tax.field.rate")), { exact: true }),
  ).toHaveCount(0);

  // Put away, after saying so, and brought back.
  await page.getByRole("button", { name: text("tax.action.archive"), exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("tax.archived.true"))).toBeVisible();
  await page.getByRole("button", { name: text("tax.action.restore"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("tax.archived.false"))).toBeVisible();
});
