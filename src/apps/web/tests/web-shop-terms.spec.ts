import { expect, test } from "@playwright/test";
import { openEntry, unique } from "./session";
import { must, openWalk, publishGoods } from "./web-walk";

// The merchant writes the shop terms. Checkout links them and will not take
// an order without the box. The walk clears the words again so the shared
// checkout row does not keep asking (spec 191).

type Call = (
  action: string,
  context: Record<string, unknown>,
) => Promise<{ ok: boolean; status: number; body: unknown; raw: string }>;

async function clearTerms(call: Call): Promise<void> {
  for (let attempt = 0; attempt < 6; attempt += 1) {
    const saved = await call("website.save_terms", { terms: "" });
    if (saved.ok) return;
    if (!saved.raw.includes("website.stale")) await must(saved, "website.save_terms");
  }
  expect(false, "website.save_terms stayed stale").toBeTruthy();
}

test("the merchant's terms show at checkout and the cart links them", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  await clearTerms(call);
  const sentence = `Bench terms ${unique()}`;
  const main = page.getByRole("main");

  await openEntry(page, text("website.nav.shop"));
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.shop.settings"), exact: true }),
  ).toBeVisible();
  await main
    .getByRole("textbox", { name: text("website.shop.terms_label"), exact: true })
    .fill(sentence);
  await main.getByRole("button", { name: text("action.save"), exact: true }).click();
  await expect(main.getByText(sentence, { exact: true })).toBeVisible();

  await page.goto(`${origin}/shop/terms`);
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.shop.terms.title"), exact: true }),
  ).toBeVisible();
  await expect(main.getByText(sentence, { exact: true })).toBeVisible();

  const name = `Bench flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);
  await page.goto(`${origin}/shop/${goods.slug}`);
  await main.getByRole("button", { name: text("website.shop.add"), exact: true }).click();
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.cart.title"), exact: true }),
  ).toBeVisible();
  await expect(
    main.getByRole("checkbox", { name: text("website.cart.terms_box"), exact: true }),
  ).toBeVisible();
  await expect(
    main.getByRole("link", { name: text("website.cart.terms_box"), exact: true }),
  ).toHaveAttribute("href", "/shop/terms");

  await clearTerms(call);
});
