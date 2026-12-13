import { expect, test } from "@playwright/test";
import { openWalk, publishGoods } from "./web-walk";

// Recently viewed products stay in the browser's cookie (spec 191). The page
// lists the others and leaves itself out. No tracking id is involved.

test("a product page lists the product the visitor just opened", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const firstName = `Bench beaker ${stamp}`;
  const secondName = `Bench flask ${stamp}`;
  const first = await publishGoods(call, `${stamp}a`, firstName, 8000);
  const second = await publishGoods(call, `${stamp}b`, secondName, 10000);
  const main = page.getByRole("main");

  await page.goto(`${origin}/shop/${first.slug}`);
  await expect(
    main.getByRole("heading", { level: 1, name: firstName, exact: true }),
  ).toBeVisible();

  await page.goto(`${origin}/shop/${second.slug}`);
  await expect(
    main.getByRole("heading", { level: 1, name: secondName, exact: true }),
  ).toBeVisible();
  const recent = main.getByRole("list", { name: text("website.shop.recent"), exact: true });
  await expect(recent.getByRole("link", { name: firstName, exact: true })).toBeVisible();
  await expect(recent.getByRole("link", { name: secondName, exact: true })).toHaveCount(0);
});
