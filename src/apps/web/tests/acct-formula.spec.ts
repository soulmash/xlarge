import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique, valueBeside } from "./session";

// turkish-on-purpose: the lira's hundredth, the unit these amounts are written in, is named in Turkish.
// A tax whose amount is a formula (spec 178). The rate is made on the tax
// form, a name the formula may not use is refused with the reason, and an
// invoice line shows the formula's amount in whole kuruş: two lira places,
// half up. The per cent on the rate is not the amount.

// turkish-on-purpose: the lira's hundredth, the unit these amounts are written in, is named in Turkish.
test("a formula tax is saved, a bad name is refused, and the invoice shows whole kuruş", async ({
  page,
}) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const five = `F${stamp}`.slice(0, 16).toUpperCase();
  const half = `H${stamp}`.slice(0, 16).toUpperCase();
  const customer = `Formula ${stamp}`;
  const sku = `FORM-${stamp}`.slice(0, 24);

  const token = await page.evaluate(() => window.sessionStorage.getItem("xlarge.session"));
  if (!token) throw new Error("signed in, but the client kept no session");
  const seed = async (action: string, context: Record<string, unknown>) => {
    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
    return response.json();
  };
  await seed("partners.create", { name: customer, kind: "customer" });
  await seed("products.create", { sku, name: "Formula goods", unit: "PCS" });

  await openEntry(page, text("tax.nav.tax"));
  await page.getByRole("button", { name: text("tax.action.create") }).click();
  await page.getByLabel(text("tax.field.code")).fill(five);
  await page.getByLabel(text("tax.field.name")).fill(`Five of base ${five}`);
  await page.getByLabel(text("tax.field.rate")).fill("20");
  await page.getByLabel(text("tax.field.formula")).fill("base + partner");
  await page.getByRole("button", { name: text("action.save") }).click();

  const reason = text("tax.formula_name").replaceAll("{name}", "partner");
  await expect(page.getByRole("alert").filter({ hasText: "partner" })).toHaveText(reason);
  await expect(page.getByRole("heading", { name: text("tax.title.new") })).toBeVisible();

  await page.getByLabel(text("tax.field.formula")).fill("base * 5 / 100");
  await page.getByRole("button", { name: text("action.save") }).click();
  await expect(page.getByRole("heading", { name: text("tax.title.list") })).toBeVisible();
  await page.getByPlaceholder(text("list.search")).fill(five);
  await page.getByRole("cell", { name: five, exact: true }).click();
  await expect(valueBeside(page, text("tax.field.formula"))).toHaveText("base * 5 / 100");

  await openEntry(page, text("invoice.nav.invoices"));
  await page.getByRole("button", { name: text("invoice.action.new"), exact: true }).click();
  const starting = page.getByRole("dialog");
  await starting.getByRole("combobox", { name: text("invoice.field.customer") }).selectOption({ label: customer });
  await starting.getByLabel(text("invoice.field.payment_days"), { exact: true }).fill("30");
  await starting.getByRole("button", { name: text("invoice.action.new"), exact: true }).click();
  await expect(page.getByRole("heading", { name: customer })).toBeVisible();

  await page.getByRole("button", { name: text("invoice.action.add_line"), exact: true }).click();
  const adding = page.getByRole("dialog");
  await adding.getByRole("combobox", { name: text("invoice.field.product") }).selectOption({ label: sku });
  await adding.getByLabel(text("invoice.field.qty"), { exact: true }).fill("2");
  await adding.getByLabel(text("invoice.field.unit_price"), { exact: true }).fill("10");
  await adding.getByRole("combobox", { name: text("invoice.field.vat_code") }).selectOption({ label: five });
  await adding.getByRole("button", { name: text("invoice.action.add_line"), exact: true }).click();

  await expect(page.getByRole("row").filter({ hasText: sku })).toContainText(five);
  await expect(valueBeside(page, text("invoice.field.net"))).toHaveText(/20,00/);
  const vat = valueBeside(page, text("invoice.field.vat"));
  await expect(vat).toHaveText(/1,00/);
  expect(await vat.textContent()).not.toMatch(/4,00/);

  // turkish-on-purpose: the lira's hundredth, the unit these amounts are written in, is named in Turkish.
  // Half up to the next kuruş: 1.005 lira is 1,01, not 1,00.
  await openEntry(page, text("tax.nav.tax"));
  await page.getByRole("button", { name: text("tax.action.create") }).click();
  await page.getByLabel(text("tax.field.code")).fill(half);
  await page.getByLabel(text("tax.field.name")).fill(`Half up ${half}`);
  await page.getByLabel(text("tax.field.rate")).fill("0");
  await page.getByLabel(text("tax.field.formula")).fill("quantity * 1.005");
  await page.getByRole("button", { name: text("action.save") }).click();
  await expect(page.getByRole("heading", { name: text("tax.title.list") })).toBeVisible();

  await openEntry(page, text("invoice.nav.invoices"));
  await page.getByRole("button", { name: text("invoice.action.new"), exact: true }).click();
  const again = page.getByRole("dialog");
  await again.getByRole("combobox", { name: text("invoice.field.customer") }).selectOption({ label: customer });
  await again.getByLabel(text("invoice.field.payment_days"), { exact: true }).fill("30");
  await again.getByRole("button", { name: text("invoice.action.new"), exact: true }).click();
  await page.getByRole("button", { name: text("invoice.action.add_line"), exact: true }).click();
  const second = page.getByRole("dialog");
  await second.getByRole("combobox", { name: text("invoice.field.product") }).selectOption({ label: sku });
  await second.getByLabel(text("invoice.field.qty"), { exact: true }).fill("1");
  await second.getByLabel(text("invoice.field.unit_price"), { exact: true }).fill("10");
  await second.getByRole("combobox", { name: text("invoice.field.vat_code") }).selectOption({ label: half });
  await second.getByRole("button", { name: text("invoice.action.add_line"), exact: true }).click();
  const rounded = valueBeside(page, text("invoice.field.vat"));
  await expect(rounded).toHaveText(/1,01/);
  expect(await rounded.textContent()).not.toMatch(/1,00/);
});
