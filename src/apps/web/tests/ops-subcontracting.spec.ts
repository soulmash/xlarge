import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// A subcontract order that is short of material, and the subcontractor's own
// page (spec 178). Sending with an empty shelf asks for the missing parts and
// leaves the order a draft; once they are on the shelf it sends. The link is
// shown once on the subcontractors screen. Opening `#subcontractor=` in the
// address is the web client's door, which only knows `#portal=`.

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

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a short order asks for material, then the subcontractor sees it (${name})`, async ({ page }) => {
    test.setTimeout(150_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const stamp = unique();
    const coater = `Coater ${stamp}`;
    const part = `Part ${stamp}`;
    const kit = `KIT-${stamp}`;
    const piece = `PART-${stamp}`;
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    await call("partners.create", { name: coater, kind: "supplier" });
    await call("products.create", { sku: kit, name: "Kit", unit: "PCS" });
    await call("products.create", { sku: piece, name: part, unit: "PCS" });
    const bill = await call("manufacturing.add_bill", { product: kit, name: `Painted kit ${stamp}` });
    await call("manufacturing.add_part", { id: bill.id, version: bill.version, product: piece, qty: "2" });

    await menu(page, text("subcontracting.nav.subcontractors"));
    await page.getByRole("button", { name: text("subcontracting.action.register"), exact: true }).click();
    const registering = page.getByRole("dialog");
    await registering
      .getByRole("combobox", { name: text("subcontracting.field.partner"), exact: true })
      .selectOption({ label: coater });
    await registering.getByRole("button", { name: text("subcontracting.action.register"), exact: true }).click();
    await expect(page.getByRole("cell", { name: coater, exact: true })).toBeVisible();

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
    const order = (await (await created).json()) as { shelf: string };
    const heading = page.getByRole("heading", { level: 1 }).filter({ hasText: /URT-F-\d{4}-\d{4}/ });
    await expect(heading).toBeVisible();
    const orderCode = ((await heading.innerText()).match(/URT-F-\d{4}-\d{4}/) ?? [])[0];
    if (orderCode === undefined) throw new Error("the order has no number");

    // Nothing is on the shelf, so sending asks for the parts and stays a draft.
    await page.getByRole("button", { name: text("subcontracting.action.send"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("alert")).toContainText(
      text("subcontracting.resupply_raised").replaceAll("{order}", orderCode),
    );
    await expect(page.getByRole("heading").getByText(text("subcontracting.state.draft"))).toBeVisible();

    await menu(page, text("purchase.nav.requests"));
    await expect(
      page.getByRole("heading", { name: text("purchase.title.requests"), exact: true }),
    ).toBeVisible();
    const requestsList = page.getByRole("button", { name: text("list.rows"), exact: true });
    if (await requestsList.isVisible()) await requestsList.click();
    await expect(page.getByRole("row").filter({ hasText: part }).first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`resupply-${name}.png`), fullPage: true });

    await call("stock.receive", { sku: piece, from: "SUPPLIER", to: order.shelf, qty: "20", value: "200" });
    await menu(page, text("subcontracting.nav.orders"));
    // The orders group by state, so the screen may open as a board; the walk
    // reads a row, once this screen has been drawn.
    await expect(
      page.getByRole("heading", { level: 1, name: text("subcontracting.title.list"), exact: true }),
    ).toBeVisible();
    const orderRows = page.getByRole("button", { name: text("list.rows"), exact: true });
    if (await orderRows.isVisible()) await orderRows.click();
    await page.getByPlaceholder(text("list.search")).fill(orderCode);
    await page.getByRole("cell", { name: orderCode, exact: true }).click();
    await page.getByRole("button", { name: text("subcontracting.action.send"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("subcontracting.state.sent"))).toBeVisible();

    await menu(page, text("subcontracting.nav.subcontractors"));
    const issuing = page.locator("form").filter({
      has: page.getByRole("button", { name: text("subcontracting.action.issue_link"), exact: true }),
    });
    await issuing
      .getByRole("combobox", { name: text("subcontracting.field.subcontractor"), exact: true })
      .selectOption({ label: coater });
    await issuing.getByRole("button", { name: text("subcontracting.action.issue_link"), exact: true }).click();
    const shown = issuing.locator("output");
    await expect(shown).toContainText("#subcontractor=");
    const secret = ((await shown.textContent()) ?? "").split("#subcontractor=")[1]?.trim() ?? "";
    expect(secret.length).toBeGreaterThan(10);

    const opened = await page.request.post("/api/v1/action", {
      data: { surfaceId: "", action: "subcontracting.portal_open", context: { link: secret } },
    });
    expect(opened.ok(), await opened.text()).toBeTruthy();
    const session = (await opened.json()) as { token?: string };
    expect(session.token).toBeTruthy();
    const seen = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${session.token}` },
      data: { surfaceId: "", action: "subcontracting.portal_orders", context: {} },
    });
    expect(seen.ok(), await seen.text()).toBeTruthy();
    const listed = (await seen.json()) as { rows: { code: string }[] };
    expect(listed.rows.some((row) => row.code === orderCode)).toBe(true);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`portal-${name}.png`), fullPage: true });
  });
}

/** A subcontractor with one draft order and a live link to their portal. */
async function aPortalLink(
  page: Page,
  call: (action: string, context: Record<string, unknown>) => Promise<Record<string, unknown>>,
  stamp: string,
): Promise<{ code: string; link: string }> {
  const coater = `Coater ${stamp}`;
  const kit = `KIT-${stamp}`;
  const piece = `PART-${stamp}`;
  const partner = (await call("partners.create", { name: coater, kind: "supplier" })) as { id: string };
  await call("products.create", { sku: kit, name: "Kit", unit: "PCS" });
  await call("products.create", { sku: piece, name: "Piece", unit: "PCS" });
  const bill = (await call("manufacturing.add_bill", { product: kit, name: `Painted kit ${stamp}` })) as {
    id: string;
    version: number;
  };
  const made = (await call("manufacturing.add_part", {
    id: bill.id,
    version: bill.version,
    product: piece,
    qty: "2",
  })) as { id: string };
  const shop = (await call("subcontracting.register", { partner: partner.id })) as { id: string };
  const order = (await call("subcontracting.create", {
    subcontractor: shop.id,
    bill: made.id,
    qty: "2",
    fee: "5",
  })) as { code: string };
  const issued = (await call("subcontracting.issue_link", { subcontractor: shop.id })) as {
    secretLink: string;
  };
  return {
    code: order.code,
    link: new URL(issued.secretLink.trim(), page.url()).href,
  };
}

test("the address with #subcontractor= is the web client's door", async ({ page }) => {
  test.setTimeout(120_000);
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const { code, link } = await aPortalLink(page, call, unique());
  expect(new URL(link).hash).toMatch(/^#subcontractor=[0-9a-f]{64}$/);
  const target = new URL(link);
  target.searchParams.set("walk", unique());

  await page.goto(target.href);
  await expect(
    page.getByRole("heading", { name: text("subcontracting.title.portal"), exact: true }),
  ).toBeVisible({ timeout: 15_000 });
  expect(page.url()).not.toContain("#subcontractor=");
  await page.getByRole("button", { name: text("list.rows"), exact: true }).click();
  await expect(page.getByRole("cell", { name: code, exact: true })).toBeVisible();
});

test("the subcontractor opens their orders from the menu", async ({ page }) => {
  test.setTimeout(120_000);
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const { code, link } = await aPortalLink(page, call, unique());
  const target = new URL(link);
  target.searchParams.set("walk", unique());

  await page.goto(target.href);
  await expect(
    page.getByRole("heading", { name: text("subcontracting.title.portal"), exact: true }),
  ).toBeVisible({ timeout: 15_000 });
  const entry = page.getByRole("button", { name: text("subcontracting.nav.portal"), exact: true });
  if (!(await entry.isVisible())) {
    const showAll = page.getByRole("button", { name: text("shell.show_all"), exact: true });
    if (await showAll.isVisible()) await showAll.click();
    else await revealEntry(page, entry);
  }
  await entry.click();
  await expect(
    page.getByRole("heading", { name: text("subcontracting.title.portal"), exact: true }),
  ).toBeVisible();
  await page.getByRole("button", { name: text("list.rows"), exact: true }).click();
  await expect(page.getByRole("cell", { name: code, exact: true })).toBeVisible();
});
