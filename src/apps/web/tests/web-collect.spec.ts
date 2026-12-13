import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// Click and collect: the visitor names an order and a published pickup point.

test("a visitor chooses a pickup point for an order", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const methodName = `Walk courier ${stamp}`;
  const pointName = `Walk counter ${stamp}`;
  const method = await must(
    await call("website.create_delivery", {
      name: methodName,
      bands: [{ kind: "flat", fromValue: 0, feeKurus: 0 }],
    }),
    "website.create_delivery",
  );
  const published = await must(
    await call("website.update_delivery", {
      id: method.id,
      version: method.version,
      published: true,
    }),
    "website.update_delivery",
  );
  const point = await must(
    await call("website.create_pickup", {
      method: published.id ?? method.id,
      name: pointName,
      city: "Ankara",
      address: "1 Counter",
    }),
    "website.create_pickup",
  );
  await must(
    await call("website.update_pickup", { id: point.id, version: point.version, published: true }),
    "website.update_pickup",
  );
  const name = `Walk flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);
  const order = `ord-${stamp}`;

  await page.goto(`${origin}/shop/${goods.slug}`);
  await page.locator('input[name="order"]').fill(order);
  await page.getByRole("button", { name: text("website.collect.choose") }).click();
  const chosen = page.locator("p").filter({ hasText: text("website.collect.chosen") });
  await expect(chosen).toBeVisible();
  await expect(chosen).toContainText(pointName);
});
