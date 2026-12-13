import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unique } from "./session";

// The shop floor (spec 116), walked at a phone's width and a laptop's and
// photographed: a run started on a work centre for an order in progress, the
// centre down for a breakdown and running again, the run stopped with its
// good count and its scrap by reason; OEE and the Pareto opened. OEE's figures
// to four places, the open-run guard, the append-only log and eight at once
// are `manufacturing/tests/rules.rs` and `just rehearse runs`.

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
  test(`a run on the floor, a breakdown, OEE and the Pareto (${name})`, async ({ page }) => {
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
    // A centre, a bill with an operation there, an order in progress.
    const code = `PR${stamp.slice(-6)}`;
    await call("products.create", { sku: `KIT-${stamp}`, name: "Kit", unit: "PCS" });
    await call("products.create", { sku: `PART-${stamp}`, name: "Part", unit: "PCS" });
    await call("manufacturing.add_centre", { code, name: `Press ${stamp}`, rate: "60", minutesADay: 480 });
    let bill = await call("manufacturing.add_bill", { product: `KIT-${stamp}`, name: "Kit" });
    bill = await call("manufacturing.add_part", { id: bill.id, version: bill.version, product: `PART-${stamp}`, qty: "1" });
    await call("manufacturing.add_step", { id: bill.id, version: bill.version, name: "Press", centre: code, minutes: "4" });
    let order = await call("manufacturing.make", { bill: bill.id, qty: "100" });
    order = await call("manufacturing.confirm", { id: order.id, version: order.version });
    order = await call("manufacturing.start", { id: order.id, version: order.version });

    // On the floor: a run started.
    await menu(page, text("manufacturing.nav.floors"));
    await page.getByRole("row").filter({ hasText: code }).first().click();
    await expect(page.getByRole("heading", { level: 1, name: code })).toBeVisible();
    await press(page.getByRole("button", { name: text("manufacturing.action.start_run"), exact: true }));
    const starting = page.getByRole("dialog");
    await starting
      .getByRole("combobox", { name: text("manufacturing.field.order"), exact: true })
      .selectOption({ label: order.code });
    await starting.getByRole("button", { name: text("manufacturing.action.start_run"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("manufacturing.machine.running"))).toBeVisible();

    // Down for a breakdown, then running again.
    await press(page.getByRole("button", { name: text("manufacturing.action.set_state"), exact: true }));
    const down = page.getByRole("dialog");
    await down
      .getByRole("combobox", { name: text("manufacturing.field.reason"), exact: true })
      .selectOption({ label: text("manufacturing.reason.breakdown") });
    await down.getByRole("button", { name: text("manufacturing.action.set_state"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("manufacturing.machine.down"))).toBeVisible();
    await press(page.getByRole("button", { name: text("manufacturing.action.set_state"), exact: true }));
    const again = page.getByRole("dialog");
    await again
      .getByRole("combobox", { name: text("manufacturing.field.state"), exact: true })
      .selectOption({ label: text("manufacturing.machine.running") });
    await again.getByRole("button", { name: text("manufacturing.action.set_state"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("manufacturing.machine.running"))).toBeVisible();

    // Stopped with 95 good and 5 damaged.
    await press(page.getByRole("button", { name: text("manufacturing.action.stop_run"), exact: true }));
    const stopping = page.getByRole("dialog");
    await stopping.getByLabel(text("manufacturing.field.good"), { exact: true }).fill("95");
    await stopping.getByLabel(text("manufacturing.field.scrap"), { exact: true }).fill("5");
    await stopping
      .getByRole("combobox", { name: text("manufacturing.field.scrap_reason"), exact: true })
      .selectOption({ label: text("manufacturing.reason.damaged") });
    await stopping.getByRole("button", { name: text("manufacturing.action.stop_run"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("manufacturing.machine.idle"))).toBeVisible();
    await expect(page.getByRole("cell", { name: order.code, exact: true }).first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`floor-${name}.png`), fullPage: true });

    // OEE and the Pareto.
    await menu(page, text("manufacturing.nav.oee"));
    await expect(page.getByRole("cell", { name: code, exact: true })).toBeVisible();
    await fits();
    await menu(page, text("manufacturing.nav.pareto"));
    await expect(page.getByRole("cell", { name: text("manufacturing.reason.damaged"), exact: true }).first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`pareto-${name}.png`), fullPage: true });
  });
}
