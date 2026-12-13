import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// A visitor browses the shop: a published product is listed and opens, a draft is not.

test("a visitor sees a published product and not a draft", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const name = `Walk flask ${stamp}`;
  const hidden = `Hidden beaker ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);
  const draftSku = `D${stamp}`.slice(0, 24);
  await must(await call("products.create", { sku: draftSku, name: hidden, unit: "PCS" }), "products.create");
  await must(
    await call("website.create_listing", {
      sku: draftSku,
      slug: `d-${stamp}`,
      priceKurus: 5000,
      description: hidden,
    }),
    "website.create_listing",
  );

  await page.goto(`${origin}/shop`);
  await expect(page.getByRole("link", { name })).toBeVisible();
  await expect(page.getByText(hidden)).toHaveCount(0);
  await page.getByRole("link", { name }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  await expect(page.getByText(goods.sku)).toBeVisible();
  await expect(page.getByRole("button", { name: text("website.shop.add") })).toBeVisible();
});
