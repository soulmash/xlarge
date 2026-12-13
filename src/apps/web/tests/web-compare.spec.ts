import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// Two products side by side, one of them a chosen size (spec 187, B20).
// Four is the most, and a fifth is refused, in `website/tests/compare.rs`.

function valueId(attribute: Record<string, any>, label: string): string {
  const values = attribute.values as { id?: string; value?: string }[] | undefined;
  const found = values?.find((row) => row.value === label && typeof row.id === "string");
  if (!found?.id) throw new Error(`no value ${label}`);
  return found.id;
}

for (const [width, height, size] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`two products sit side by side, one of them a size (${size})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const { text, stamp, origin, call } = await openWalk(page);
    test.setTimeout(120_000);
    const name = `Walk flask ${stamp}`;
    const sku = `W${stamp}`.slice(0, 24);
    const slug = `w-${stamp}`;
    const beaker = `Walk beaker ${stamp}`;

    const product = await must(
      await call("products.create", { sku, name, unit: "PCS" }),
      "products.create",
    );
    const sizeAttr = await must(
      await call("products.add_attribute", { name: `Sz${stamp}`.slice(0, 40), values: ["M", "L"] }),
      "products.add_attribute",
    );
    await must(
      await call("products.set_attributes", {
        id: product.id,
        version: product.version,
        attributes: [sizeAttr.id],
      }),
      "products.set_attributes",
    );
    await must(
      await call("products.add_variant", {
        product: product.id,
        values: [valueId(sizeAttr, "M")],
        priceExtra: 1500,
      }),
      "products.add_variant",
    );
    const listing = await must(
      await call("website.create_listing", { sku, slug, priceKurus: 2500, description: name }),
      "website.create_listing",
    );
    await must(
      await call("website.update_listing", {
        id: listing.id,
        version: listing.version,
        published: true,
      }),
      "website.update_listing",
    );
    const plain = await publishGoods(call, `b${stamp}`, beaker, 1000);

    await page.goto(`${origin}/shop/${slug}`);
    await expect(page.getByRole("link", { name: text("website.compare.open") })).toBeVisible();
    await expect(page.getByText("40.00 TRY")).toBeVisible();
    await page.getByRole("button", { name: text("website.compare.add") }).click();

    await expect(page.getByRole("heading", { name: text("website.compare.title") })).toBeVisible();
    await expect(page.locator("table.compare")).toBeVisible();
    await expect(page.getByRole("link", { name: `${name} · M` })).toBeVisible();
    await expect(page.getByText("40.00 TRY")).toBeVisible();
    await expect(page.getByRole("button", { name: text("website.compare.remove") })).toBeVisible();
    // The rule is in the page's style element. Playwright's toContainText reads
    // visible text, and a style element has none, so the source is what is checked.
    expect(await page.content()).toContain("max-width:40rem");

    await page.goto(`${origin}/shop/${plain.slug}`);
    await page.getByRole("button", { name: text("website.compare.add") }).click();
    await expect(page.getByRole("link", { name: beaker, exact: true })).toBeVisible();
    await expect(page.getByText("10.00 TRY")).toBeVisible();
    await expect(page.getByRole("button", { name: text("website.compare.remove") })).toHaveCount(2);
  });
}
