import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// The shop product page shows the product's words, a picture, an alternative
// and an accessory (spec 191).

test("a visitor sees the product's description, picture and neighbours", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const goods = await publishGoods(call, stamp, `Walk flask ${stamp}`, 10000);
  const alt = await publishGoods(call, `${stamp}a`, `Walk beaker ${stamp}`, 8000);
  const extra = await publishGoods(call, `${stamp}b`, `Walk stand ${stamp}`, 4000);
  const found = await must(await call("products.scan", { code: goods.sku }), "products.scan");
  const altRow = await must(await call("products.scan", { code: alt.sku }), "products.scan");
  const extraRow = await must(await call("products.scan", { code: extra.sku }), "products.scan");
  const words = `Bench glass ${stamp}`;
  await must(
    await call("products.update", {
      id: found.id,
      version: found.version,
      websiteDescription: words,
      websiteImages: ["https://cdn.example/flask.jpg"],
      alternatives: [altRow.id],
      accessories: [extraRow.id],
    }),
    "products.update",
  );

  await page.goto(`${origin}/shop/${goods.slug}`);
  await expect(page.getByText(words)).toBeVisible();
  await expect(page.locator(`img[src="https://cdn.example/flask.jpg"]`)).toBeVisible();
  await expect(page.getByRole("heading", { name: text("website.shop.alternatives") })).toBeVisible();
  await expect(page.getByRole("link", { name: `Walk beaker ${stamp}` })).toBeVisible();
  await expect(page.getByRole("heading", { name: text("website.shop.accessories") })).toBeVisible();
  await expect(page.getByRole("link", { name: `Walk stand ${stamp}` })).toBeVisible();
});
