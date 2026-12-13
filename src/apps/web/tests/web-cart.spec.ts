import { expect, test } from "@playwright/test";
import { openWalk, publishGoods } from "./web-walk";

// A visitor adds a product from its page. The cart shows the name, the quantity and the goods in lira.

test("a visitor adds a product and sees it in the cart", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const name = `Walk flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);

  await page.goto(`${origin}/shop/${goods.slug}`);
  await page.getByRole("button", { name: text("website.shop.add") }).click();
  await expect(page.getByRole("heading", { name: text("website.cart.title") })).toBeVisible();
  await expect(page.getByText(name)).toBeVisible();
  await expect(page.getByText(`${name} 1 100.00 TRY`)).toBeVisible();
  await expect(page.getByText(`${text("website.cart.goods")} 100.00 TRY`)).toBeVisible();
});
