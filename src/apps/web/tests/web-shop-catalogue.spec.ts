import { expect, test } from "@playwright/test";
import { must, openWalk } from "./web-walk";

// The catalogue shows a price, a ribbon, and a category with its crumbs.

test("the shop lists a price, a ribbon and a category", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const productName = `Bench flask ${stamp}`;
  const glassName = `Glass ${stamp}`;
  const beakerName = `Beakers ${stamp}`;
  const main = page.getByRole("main");
  const glass = await must(
    await call("website.create_category", { name: glassName, slug: `g-${stamp}` }),
    "website.create_category",
  );
  const beakers = await must(
    await call("website.create_category", {
      name: beakerName,
      slug: `b-${stamp}`,
      parent: glass.id,
    }),
    "website.create_category",
  );
  const sku = `W${stamp}`.slice(0, 24);
  const slug = `w-${stamp}`;
  await must(
    await call("products.create", { sku, name: productName, unit: "PCS" }),
    "products.create",
  );
  const listing = await must(
    await call("website.create_listing", {
      sku,
      slug,
      priceKurus: 10000,
      description: productName,
      category: beakers.id,
    }),
    "website.create_listing",
  );
  await must(
    await call("website.update_listing", {
      id: listing.id,
      version: listing.version,
      published: true,
      ribbon: "new",
    }),
    "website.update_listing",
  );

  await page.goto(`${origin}/shop`);
  await expect(
    main.getByRole("heading", { level: 1, name: text("website.shop.title"), exact: true }),
  ).toBeVisible();
  await expect(main.getByRole("link", { name: productName, exact: true })).toBeVisible();
  // Other walks' products share the shop: look inside this product's card.
  const card = main.getByRole("listitem").filter({
    has: page.getByRole("link", { name: productName, exact: true }),
  });
  await expect(card.getByText("100.00 TRY", { exact: true })).toBeVisible();
  await expect(card.getByText(text("website.shop.ribbon.new"), { exact: true })).toBeVisible();
  await expect(main.getByRole("link", { name: glassName, exact: true })).toBeVisible();

  await main.getByRole("link", { name: beakerName, exact: true }).click();
  await expect(main.getByRole("heading", { level: 1, name: beakerName, exact: true })).toBeVisible();
  await expect(
    main.getByRole("link", { name: text("website.shop.title"), exact: true }),
  ).toBeVisible();
  await expect(main.getByRole("link", { name: glassName, exact: true })).toBeVisible();
  await expect(main.getByText("100.00 TRY", { exact: true })).toBeVisible();
  await expect(main.getByText(text("website.shop.ribbon.new"), { exact: true })).toBeVisible();

  await main.getByRole("link", { name: productName, exact: true }).click();
  await expect(
    main.getByRole("heading", { level: 1, name: productName, exact: true }),
  ).toBeVisible();
  await expect(main.getByText(text("website.shop.ribbon.new"), { exact: true })).toBeVisible();
  await expect(main.getByRole("link", { name: beakerName, exact: true })).toBeVisible();
});

// A grid, a price sort in the address, and a base-unit price (spec 191).

test("the catalogue is a grid sorted by price and shows the price per kilogram", async ({
  page,
}) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const productName = `Bench salt ${stamp}`;
  const main = page.getByRole("main");
  const sku = `S${stamp}`.slice(0, 24);
  const slug = `s-${stamp}`;
  await must(
    await call("products.create", { sku, name: productName, unit: "G" }),
    "products.create",
  );
  const listing = await must(
    await call("website.create_listing", {
      sku,
      slug,
      priceKurus: 10000,
      description: productName,
    }),
    "website.create_listing",
  );
  await must(
    await call("website.update_listing", {
      id: listing.id,
      version: listing.version,
      published: true,
      contentQty: 500,
    }),
    "website.update_listing",
  );

  await page.goto(`${origin}/shop?view=grid&sort=price_asc`);
  const catalogue = main.getByRole("list", {
    name: text("website.shop.catalogue"),
    exact: true,
  });
  await expect(
    main.getByRole("link", { name: text("website.shop.view.grid"), exact: true }),
  ).toHaveAttribute("aria-current", "true");
  const card = catalogue.getByRole("listitem").filter({
    has: page.getByRole("link", { name: productName, exact: true }),
  });
  await expect(card.getByText("200.00 TRY", { exact: true })).toBeVisible();
  await expect(card.getByText(text("website.shop.per_kg"), { exact: true })).toBeVisible();

  await card.getByRole("link", { name: productName, exact: true }).click();
  await expect(
    main.getByRole("heading", { level: 1, name: productName, exact: true }),
  ).toBeVisible();
  await expect(main.getByText("200.00 TRY", { exact: true })).toBeVisible();
  await expect(main.getByText(text("website.shop.per_kg"), { exact: true })).toBeVisible();
});
