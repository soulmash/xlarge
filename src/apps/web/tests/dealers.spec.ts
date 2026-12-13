import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Dealers (spec 086), walked at a phone's width and a laptop's and
// photographed: a partner made a dealer is on the Dealers list and opens; an
// invitation shows its code once; the catalog shows a product opened at a
// price and the tiers; the partner's own screen shows the dealer's card. The
// door Yerly's server calls is the server's walk (`dealer_walks.rs`) and
// `just rehearse dealers`.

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

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a dealer is made, invited and offered the catalog (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const company = `Dealer ${unique()}`;
    const sku = `DL-${unique()}`.slice(0, 20);
    const partner = await call("partners.create", { name: company, kind: "customer" });
    await call("products.create", { sku, name: `Paper ${sku}`, unit: "PCS" });
    await call("dealers.mark", { partner: partner.id, tier: "gold", territory: "Aegean", creditLimit: "5000" });
    await call("dealers.open_product", { product: sku, price: "100", vat: "KDV20" });

    // The list, and the dealer's own screen.
    await menu(page, text("dealers.nav.dealers"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("dealers.title.dealers"), exact: true }),
    ).toBeVisible();
    const row = page.getByRole("row").filter({ hasText: company });
    await expect(row).toContainText(text("dealers.tier.gold"));
    await row.click();
    await expect(page.getByRole("heading", { name: company })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // An invitation: its code shown once, under the form.
    await page.getByRole("button", { name: text("dealers.action.invite"), exact: true }).click();
    await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByText(/^[0-9A-Z]{5}-[0-9A-Z]{5}$/)).toBeVisible();
    await expect(page.getByText(text("dealers.link_state.pending"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`dealer-${name}.png`), fullPage: true });

    // The catalog, with the product at its price and the four tiers.
    await menu(page, text("dealers.nav.catalog"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("dealers.title.catalog"), exact: true }),
    ).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: sku })).toBeVisible();
    await expect(page.getByRole("cell", { name: text("dealers.tier.platinum"), exact: true })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`dealer-catalog-${name}.png`), fullPage: true });
  });
}
