import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// An accessory is offered in one step when the product is added (spec 191).
// An alternative stays off that step. Accept adds the ticked one.

test("adding a product offers its accessory and accept puts both in the cart", async ({
  page,
}) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const flaskName = `Bench flask ${stamp}`;
  const standName = `Bench stand ${stamp}`;
  const beakerName = `Bench beaker ${stamp}`;
  const flask = await publishGoods(call, `${stamp}f`, flaskName, 2500);
  const stand = await publishGoods(call, `${stamp}s`, standName, 500);
  const beaker = await publishGoods(call, `${stamp}b`, beakerName, 900);
  const flaskRow = await must(await call("products.scan", { code: flask.sku }), "products.scan");
  const standRow = await must(await call("products.scan", { code: stand.sku }), "products.scan");
  const beakerRow = await must(
    await call("products.scan", { code: beaker.sku }),
    "products.scan",
  );
  await must(
    await call("products.update", {
      id: flaskRow.id,
      version: flaskRow.version,
      alternatives: [beakerRow.id],
      accessories: [standRow.id],
    }),
    "products.update",
  );

  const main = page.getByRole("main");
  await page.goto(`${origin}/shop/${flask.slug}`);
  await main.getByRole("button", { name: text("website.shop.add"), exact: true }).click();
  await expect(
    main.getByRole("heading", {
      level: 1,
      name: text("website.shop.optional.title"),
      exact: true,
    }),
  ).toBeVisible();
  await expect(
    main.getByRole("button", { name: text("website.shop.optional.accept"), exact: true }),
  ).toBeVisible();
  await expect(
    main.getByRole("button", { name: text("website.shop.optional.decline"), exact: true }),
  ).toBeVisible();
  await expect(main.getByRole("checkbox", { name: beakerName, exact: true })).toHaveCount(0);
  await main.getByRole("checkbox", { name: standName, exact: true }).check();
  await main
    .getByRole("button", { name: text("website.shop.optional.accept"), exact: true })
    .click();

  await expect(
    main.getByRole("heading", { level: 1, name: text("website.cart.title"), exact: true }),
  ).toBeVisible();
  await expect(main.getByText(`${flaskName} 1 25.00 TRY`, { exact: true })).toBeVisible();
  await expect(main.getByText(`${standName} 1 5.00 TRY`, { exact: true })).toBeVisible();
});
