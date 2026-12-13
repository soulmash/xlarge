import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// A debit note on a supplier's invoice (spec 196).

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

test("a supplier invoice takes a debit note on a chosen day", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const tag = unique();
  const supplier = `Debit mill ${tag}`;
  const sku = `PDBT-${tag}`;
  const number = `PDBT-${tag}`;
  const today = new Date().toISOString().slice(0, 10);
  const partner = await call("partners.create", { name: supplier, kind: "supplier" });
  await call("products.create", { sku, name: "Debited salt", unit: "KG" });
  const tiers = await call("approvals.policies", {});
  for (const tier of tiers.rows ?? []) {
    if (tier.subject === "purchase.order" && Number(tier.fromAmount) < 1_000_000) {
      await call("approvals.update_policy", {
        id: tier.id,
        version: tier.version,
        fromAmount: "1000000",
      });
    }
  }
  const made = await call("purchase.create_order", { partner: partner.id });
  await call("purchase.add_line", {
    id: made.id,
    product: sku,
    qty: "1",
    unitPrice: "40",
    vatCode: "KDV20A",
  });
  const now = await call("purchase.order", { id: made.id });
  await call("purchase.submit", { id: made.id, version: now.version });
  const approved = await call("purchase.order", { id: made.id });
  await call("purchase.receive", { id: approved.lines[0].id, qty: "1", place: "STOCK" });
  await call("purchase.enter_invoice", { id: made.id, number, day: today, net: "40", vat: "8" });

  await openEntry(page, text("purchase.nav.orders"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { level: 1, name: text("purchase.title.orders"), exact: true }),
  ).toBeVisible();
  await screen.getByRole("cell", { name: supplier, exact: true }).click();
  await expect(
    screen.getByRole("heading", { level: 1, name: approved.code, exact: true }),
  ).toBeVisible();
  await screen.getByRole("cell", { name: number, exact: true }).click();
  await expect(screen.getByRole("heading", { level: 1, name: number, exact: true })).toBeVisible();
  await screen.getByRole("button", { name: text("purchase.action.debit_note"), exact: true }).click();
  const dialog = page.getByRole("dialog", { name: text("purchase.action.debit_note"), exact: true });
  await dialog.getByLabel(text("purchase.field.invoice_day"), { exact: true }).fill("2025-06-01");
  await dialog.getByLabel(text("purchase.field.invoice_net"), { exact: true }).fill("10");
  await dialog.getByLabel(text("purchase.field.invoice_vat"), { exact: true }).fill("2");
  await dialog.getByLabel(text("purchase.field.reason"), { exact: true }).fill(`Difference ${tag}`);
  const saved = page.waitForResponse(
    (response) =>
      response.request().method() === "POST" &&
      (response.request().postData() ?? "").includes("purchase.debit_note"),
  );
  await dialog.getByRole("button", { name: text("purchase.action.debit_note"), exact: true }).click();
  const response = await saved;
  expect(response.ok(), await response.text()).toBeTruthy();
  const body = await response.json();
  expect(body.number).toMatch(/^DBT2025\d{9}$/);
  expect(body.day).toBe("2025-06-01");
  await expect(dialog).toBeHidden();
});
