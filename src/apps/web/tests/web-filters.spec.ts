import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// The shop list keeps a product when a live variant carries the named value
// (spec 191). A product with only its default variant drops out once a value
// is named.

function valueId(attribute: Record<string, any>, label: string): string {
  const values = attribute.values as { id?: string; value?: string }[] | undefined;
  const found = values?.find((row) => row.value === label && typeof row.id === "string");
  if (!found?.id) throw new Error(`no value ${label}`);
  return found.id;
}

test("the shop list filters by a size", async ({ page }) => {
  const { stamp, origin, call } = await openWalk(page);
  const flask = await publishGoods(call, stamp, `Walk flask ${stamp}`, 10000);
  const beaker = await publishGoods(call, `${stamp}b`, `Walk beaker ${stamp}`, 8000);
  const flaskRow = await must(await call("products.scan", { code: flask.sku }), "products.scan");
  const beakerRow = await must(await call("products.scan", { code: beaker.sku }), "products.scan");
  const size = await must(
    await call("products.add_attribute", {
      name: `Sz${stamp}`.slice(0, 40),
      values: ["M", "S"],
    }),
    "products.add_attribute",
  );
  const medium = valueId(size, "M");
  const small = valueId(size, "S");
  await must(
    await call("products.set_attributes", {
      id: flaskRow.id,
      version: flaskRow.version,
      attributes: [size.id],
    }),
    "products.set_attributes",
  );
  await must(
    await call("products.set_attributes", {
      id: beakerRow.id,
      version: beakerRow.version,
      attributes: [size.id],
    }),
    "products.set_attributes",
  );
  await must(
    await call("products.add_variant", {
      product: flaskRow.id,
      values: [medium],
      priceExtra: 0,
    }),
    "products.add_variant",
  );
  await must(
    await call("products.add_variant", {
      product: beakerRow.id,
      values: [small],
      priceExtra: 0,
    }),
    "products.add_variant",
  );

  await page.goto(`${origin}/shop`);
  await expect(page.getByRole("link", { name: `Walk flask ${stamp}` })).toBeVisible();
  await expect(page.getByRole("link", { name: `Walk beaker ${stamp}` })).toBeVisible();
  await page.goto(`${origin}/shop?a=${medium}`);
  await expect(page.getByRole("link", { name: `Walk flask ${stamp}` })).toBeVisible();
  await expect(page.getByRole("link", { name: `Walk beaker ${stamp}` })).toHaveCount(0);
  const sizeName = `Sz${stamp}`.slice(0, 40);
  await expect(
    page.locator("section", { hasText: sizeName }).locator('a[aria-current="true"]'),
  ).toHaveText("M");
});
