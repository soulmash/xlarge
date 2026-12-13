import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unique } from "./session";

// Field service (spec 090), walked at a phone's width and a laptop's and
// photographed: a job given to the person signed in, opened from My jobs
// today, started, a part from the van added and the job completed with a
// note. Parts the van has not got, the books and the invoice are
// `service/tests/rules.rs` and `service_walks.rs`.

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
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** Today where the workspace is, at a late hour, as a date-and-time box sends it. */
function laterToday(): string {
  const day = new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Istanbul" }).format(new Date());
  return `${day}T23:45`;
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a technician starts today's job, adds a part and completes it (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const sku = `SV-${unique()}`.slice(0, 20);
    const customer = `Hotel ${unique()}`;
    const product = await call("products.create", { sku, name: `Filter ${sku}`, unit: "PCS" });
    await call("sales.set_price", { id: `product:${product.id}`, price: "150", vat: "KDV20" });
    await call("stock.receive", { sku, from: "SUPPLIER", to: "STOCK", qty: "2" });
    const partner = await call("partners.create", { name: customer, kind: "customer" });
    const me = await call("service.people", {});
    await call("service.plan", {
      partner: partner.id,
      plannedAt: laterToday(),
      description: "Service the boiler",
      technician: me.rows[0].email,
      // An unnamed shelf is the first internal place by code. This walk
      // stocked STOCK, so it names that place.
      shelf: "STOCK",
    });

    await menu(page, text("service.nav.today"));
    await expect(page.getByRole("heading", { level: 1, name: text("service.title.today"), exact: true })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`service-today-${name}.png`), fullPage: true });
    await page.getByRole("row").filter({ hasText: customer }).click();

    await expect(page.getByRole("heading", { level: 1, name: /SRV-\d{4}-\d{4}/ })).toBeVisible();
    await press(page.getByRole("button", { name: text("service.action.start"), exact: true }));
    // The screen is drawn again when the job starts, which closes a dialog
    // opened on the screen it replaces. The part is added once it is underway.
    await expect(page.getByRole("heading").getByText(text("service.state.in_progress"))).toBeVisible();
    await press(page.getByRole("button", { name: text("service.action.add_part"), exact: true }));
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("service.field.product"), { exact: true }).fill(sku);
    await adding.getByRole("button", { name: text("service.action.add_part"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: `Filter ${sku}` })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    await press(page.getByRole("button", { name: text("service.action.complete"), exact: true }));
    const completing = page.getByRole("dialog");
    await completing.getByLabel(text("service.field.note"), { exact: true }).fill("Boiler serviced");
    await completing.getByRole("button", { name: text("service.action.complete"), exact: true }).click();
    await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("service.state.done"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`service-job-${name}.png`), fullPage: true });
  });
}
