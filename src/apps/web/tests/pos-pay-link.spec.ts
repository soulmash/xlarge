import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// The till shows the pay-link QR for the open sale.

test.describe.configure({ mode: "serial" });

async function caller(page: Page, token: string) {
  return async (action: string, context: Record<string, unknown>) => {
    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
    return response.json();
  };
}

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

test("the till shows the pay-link QR", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const stamp = unique();
  const sku = `PL-${stamp}`.slice(0, 20);
  const till = `Till ${stamp}`;
  const product = await call("products.create", { sku, name: `Paper ${sku}`, unit: "PCS" });
  await call("sales.set_price", { id: `product:${product.id}`, price: "100", vat: "KDV20" });
  await call("stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "5" });
  const made = await call("pos.add_till", { name: till, shelf: "STOCK", discountLimit: "100" });
  await call("pos.open_session", { till: made.id, openingCash: "0" });
  // A server of one's own has no trial, so the till cannot use the demo
  // provider. Havale is on, against a till account, and the QR is that link.
  const iban = anIban();
  await call("bank.add_account", {
    name: `Till bank ${stamp}`,
    bank: "Ziraat",
    iban,
    ledgerAccount: "102",
  });
  await call("payment.save", {
    kind: "transfer",
    enabled: true,
    iban,
    currency: "TRY",
    version: 0,
  });

  await menu(page, text("pos.nav.sales"));
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await page.getByRole("combobox", { name: text("pos.field.till") }).selectOption({ label: till });
  await page.getByRole("button", { name: text("pos.action.open_sale"), exact: true }).click();
  await page.getByLabel(text("pos.field.product"), { exact: true }).fill(sku);
  await page.getByLabel(text("pos.field.qty"), { exact: true }).fill("1");
  await page.getByRole("button", { name: text("pos.action.add_line"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: `Paper ${sku}` })).toBeVisible();
  await page.getByRole("button", { name: text("pos.action.open_pay_link"), exact: true }).click();
  const qr = page.getByRole("img", { name: text("pos.field.pay_link") });
  await expect(qr).toBeVisible();
  await expect(qr).toHaveAttribute("src", /svg/);
});

/** A Turkish IBAN of its own for this walk: its mod-97 check digits worked out. */
function anIban(): string {
  const account = String(Date.now()).padStart(16, "0").slice(-16);
  const bban = `00010${"0"}${account}`;
  const digits = `${bban}TR00`.replace(/[A-Z]/g, (letter) => String(letter.charCodeAt(0) - 55));
  return `TR${String(98n - (BigInt(digits) % 97n)).padStart(2, "0")}${bban}`;
}
