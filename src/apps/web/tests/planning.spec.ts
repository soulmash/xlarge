import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Planning and subcontracting (spec 117), walked at a phone's width and a
// laptop's and photographed: a bought product below its reorder point
// suggested and turned into a material request; a supplier registered as a
// subcontractor, an order to it written, its components sent and the goods
// received back. The suggestion's arithmetic, the low-stock bell once a fall,
// the overdue request's bell and the fee in the books are the modules' own
// tests and `subcontracting_walks.rs`.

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
  test(`a suggestion turned into a request, and an order to a subcontractor (${name})`, async ({ page }) => {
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

    // A bought product with nothing on hand and a reorder point of 10.
    const glove = `GLOVE-${stamp}`;
    const bought = await call("products.create", { sku: glove, name: "Gloves", unit: "PCS" });
    await call("stock.set_product_stock", { id: bought.id, reorderPoint: "10" });
    await menu(page, text("manufacturing.nav.planning"));
    await expect(page.getByRole("heading", { level: 1, name: text("manufacturing.title.planning") })).toBeVisible();
    // In the suggestions and in the plans.
    await expect(page.getByRole("row").filter({ hasText: glove })).toHaveCount(2);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`planning-${name}.png`), fullPage: true });
    await page.getByRole("button", { name: text("manufacturing.action.convert"), exact: true }).click();
    const converting = page.getByRole("dialog");
    await converting
      .getByRole("combobox", { name: text("manufacturing.field.product"), exact: true })
      .selectOption({ label: glove });
    await converting.getByRole("button", { name: text("manufacturing.action.convert"), exact: true }).click();
    // Requested, it is on order: left in the plans alone.
    await expect(page.getByRole("row").filter({ hasText: glove })).toHaveCount(1);

    // A supplier, a component on the shelf and a bill of two of it a kit.
    const coater = `Coater ${stamp}`;
    await call("partners.create", { name: coater, kind: "supplier" });
    await call("products.create", { sku: `KIT-${stamp}`, name: "Kit", unit: "PCS" });
    await call("products.create", { sku: `PART-${stamp}`, name: "Part", unit: "PCS" });
    const bill = await call("manufacturing.add_bill", { product: `KIT-${stamp}`, name: `Painted kit ${stamp}` });
    await call("manufacturing.add_part", { id: bill.id, version: bill.version, product: `PART-${stamp}`, qty: "2" });

    // Registered as a subcontractor.
    await menu(page, text("subcontracting.nav.subcontractors"));
    await page.getByRole("button", { name: text("subcontracting.action.register"), exact: true }).click();
    const registering = page.getByRole("dialog");
    await registering
      .getByRole("combobox", { name: text("subcontracting.field.partner"), exact: true })
      .selectOption({ label: coater });
    await registering.getByRole("button", { name: text("subcontracting.action.register"), exact: true }).click();
    await expect(page.getByRole("cell", { name: coater, exact: true })).toBeVisible();
    await fits();

    // An order of ten kits at 5.00 a kit, sent and received.
    await menu(page, text("subcontracting.nav.orders"));
    await page.getByRole("button", { name: text("subcontracting.action.create"), exact: true }).click();
    const ordering = page.getByRole("dialog");
    await ordering
      .getByRole("combobox", { name: text("subcontracting.field.subcontractor"), exact: true })
      .selectOption({ label: coater });
    await ordering
      .getByRole("combobox", { name: text("subcontracting.field.bill"), exact: true })
      .selectOption({ label: `Painted kit ${stamp}` });
    await ordering.getByLabel(text("subcontracting.field.qty"), { exact: true }).fill("10");
    await ordering.getByLabel(text("subcontracting.field.fee"), { exact: true }).fill("5");
    const created = page.waitForResponse(
      (response) => response.ok() && (response.request().postData()?.includes("subcontracting.create") ?? false),
    );
    await ordering.getByRole("button", { name: text("subcontracting.action.create"), exact: true }).click();
    // An unnamed shelf is the first internal place by code. Another walk may
    // have added one that sorts before STOCK, so the parts go on the place
    // this order uses.
    const order = (await (await created).json()) as { shelf: string };
    await call("stock.receive", { sku: `PART-${stamp}`, from: "SUPPLIER", to: order.shelf, qty: "20", value: "200" });
    await expect(page.getByRole("heading").getByText(text("subcontracting.state.draft"))).toBeVisible();
    await page.getByRole("button", { name: text("subcontracting.action.send"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("subcontracting.state.sent"))).toBeVisible();
    await page.getByRole("button", { name: text("subcontracting.action.receive"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("subcontracting.state.received"))).toBeVisible();
    await expect(page.getByRole("cell", { name: `PART-${stamp}`, exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`subcontract-${name}.png`), fullPage: true });
  });
}
