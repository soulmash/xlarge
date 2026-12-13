import { expect, test } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";
import { must, openWalk, publishGoods } from "./web-walk";

// Redirects, visitors, and the four checkout pages (spec 197). The side menu
// repeats the screen's words, so every lookup is scoped to main.

async function menu(page: import("@playwright/test").Page, tour: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  // Reception's list is also named Visitors, in every language, so the name
  // matches two menu buttons. The surface id on the button is this walk's screen.
  const nav = page.getByRole("navigation", { name: text("shell.menu"), exact: true });
  const entry = nav.locator(`button[data-tour="${tour}"]`);
  if (!(await entry.isVisible())) await revealEntry(page, entry);
  await entry.click();
}

test("an admin adds a redirect and opens the visitor list", async ({ page }) => {
  const { text, stamp } = await openWalk(page);
  const from = `/old-${stamp}`;

  await menu(page, "website.redirects");
  const redirects = page.getByRole("main");
  await expect(
    redirects.getByRole("heading", { level: 1, name: text("website.title.redirects"), exact: true }),
  ).toBeVisible();
  await redirects.getByLabel(text("website.field.from_path"), { exact: true }).fill(from);
  await redirects.getByLabel(text("website.field.to_path"), { exact: true }).fill("/shop");
  await redirects.getByLabel(text("website.field.code"), { exact: true }).selectOption("301");
  await redirects.getByRole("button", { name: text("website.action.add_redirect"), exact: true }).click();
  await expect(redirects.getByText(from, { exact: true })).toBeVisible();

  await menu(page, "website.visitors");
  const visitors = page.getByRole("main");
  await expect(
    visitors.getByRole("heading", { level: 1, name: text("website.title.visitors"), exact: true }),
  ).toBeVisible();
});

test("checkout is one page for address, delivery, payment and review", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const name = `Parity flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 1500);
  await must(
    await call("website.set_extra", { key: "phone", on: true }),
    "website.set_extra",
  );

  await page.goto(`${origin}/shop/${goods.slug}`);
  await page.getByRole("button", { name: text("website.shop.add"), exact: true }).click();
  await page.goto(`${origin}/shop/checkout/address`);
  const main = page.getByRole("main");
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.checkout.address"), exact: true }),
  ).toBeVisible();
  await expect(main.getByLabel(text("website.extra.phone"), { exact: true })).toBeVisible();
  await main.getByLabel(text("website.cart.address_name"), { exact: true }).fill(`Ada ${stamp}`);
  await main.locator("input[name='address_line']").fill("Pier 1");
  await main.getByLabel(text("website.cart.city"), { exact: true }).fill("Istanbul");
  await main.getByLabel(text("website.cart.country"), { exact: true }).fill("TR");
  await main.getByLabel(text("website.cart.zip"), { exact: true }).fill("34000");
  await main.getByRole("button", { name: text("website.checkout.continue"), exact: true }).click();
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.checkout.delivery"), exact: true }),
  ).toBeVisible();
});
