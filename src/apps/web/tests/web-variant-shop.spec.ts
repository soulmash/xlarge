import { expect, test } from "@playwright/test";
import { WALK_TRANSFER_IBAN } from "./session";
import { must, openWalk } from "./web-walk";

// A shopper picks a size and sees that size's price (spec 187). A size with
// no variant is not for sale. Size M is received onto its own shelf, then the
// shopper checks that size out. The priced line and two sizes as two lines
// are `website/tests/variants.rs`.

type Call = (
  action: string,
  context: Record<string, unknown>,
) => Promise<{ ok: boolean; status: number; body: unknown; raw: string }>;

function valueId(attribute: Record<string, any>, label: string): string {
  const values = attribute.values as { id?: string; value?: string }[] | undefined;
  const found = values?.find((row) => row.value === label && typeof row.id === "string");
  if (!found?.id) throw new Error(`no value ${label}`);
  return found.id;
}

/** The checkout pages, tried again when another walk saved the row first. */
async function saveShop(call: Call, distance: string, preliminary: string): Promise<void> {
  for (let version = 0; version < 8; version += 1) {
    const saved = await call("website.save_shop", {
      distanceSlug: distance,
      preliminarySlug: preliminary,
      version,
    });
    if (saved.ok) return;
    if (!saved.raw.includes("website.stale")) await must(saved, "website.save_shop");
  }
  expect(false, "website.save_shop stayed stale").toBeTruthy();
}

async function saveTransfer(call: Call): Promise<void> {
  for (let attempt = 0; attempt < 6; attempt += 1) {
    const settings = await must(await call("payment.settings", {}), "payment.settings");
    const providers = (settings.providers ?? []) as { kind?: string; version?: number }[];
    const transfer = providers.find((row) => row.kind === "transfer");
    const saved = await call("payment.save", {
      kind: "transfer",
      enabled: true,
      iban: WALK_TRANSFER_IBAN,
      currency: "TRY",
      version: transfer?.version ?? 0,
    });
    if (saved.ok) return;
    if (!saved.raw.includes("payment.stale")) await must(saved, "payment.save");
  }
  expect(false, "payment.save stayed stale").toBeTruthy();
}

for (const [width, height, size] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a shopper picks a size and checks that size out (${size})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const { text, stamp, origin, call } = await openWalk(page);
    test.setTimeout(150_000);
    const name = `Walk flask ${stamp}`;
    const sku = `W${stamp}`.slice(0, 24);
    const slug = `w-${stamp}`;
    const distance = `distance-${stamp}`;
    const preliminary = `preliminary-${stamp}`;

    for (const pageSlug of [distance, preliminary]) {
      const created = await must(
        await call("website.create", { slug: pageSlug, title: pageSlug }),
        "website.create",
      );
      await must(
        await call("website.update", { id: created.id, version: created.version, published: true }),
        "website.update",
      );
    }
    await saveShop(call, distance, preliminary);
    const banked = await call("bank.add_account", {
      name: `Walk bank ${stamp}`,
      bank: "Walk Bank",
      iban: WALK_TRANSFER_IBAN,
      currency: "TRY",
      ledgerAccount: "102",
    });
    if (!banked.ok && !banked.raw.includes("bank.iban_taken")) {
      await must(banked, "bank.add_account");
    }
    await saveTransfer(call);
    const methodName = `Walk courier ${stamp}`;
    const method = await must(
      await call("website.create_delivery", {
        name: methodName,
        bands: [{ kind: "flat", fromValue: 0, feeKurus: 0 }],
      }),
      "website.create_delivery",
    );
    await must(
      await call("website.update_delivery", {
        id: method.id,
        version: method.version,
        published: true,
      }),
      "website.update_delivery",
    );

    const product = await must(
      await call("products.create", { sku, name, unit: "PCS" }),
      "products.create",
    );
    const sizeAttr = await must(
      await call("products.add_attribute", { name: `Sz${stamp}`.slice(0, 40), values: ["M", "S"] }),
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
    // 25.00 TRY on the listing, 15.00 TRY extra on M. S has no variant.
    // One of M on its own shelf, so pay can place the order.
    const medium = await must(
      await call("products.add_variant", {
        product: product.id,
        values: [valueId(sizeAttr, "M")],
        priceExtra: 1500,
      }),
      "products.add_variant",
    );
    if (typeof medium.id !== "string") throw new Error("no variant");
    await must(
      await call("stock.receive", {
        sku,
        variant: medium.id,
        from: "SUPPLIER",
        to: "STOCK",
        qty: "1",
      }),
      "stock.receive",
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

    await page.goto(`${origin}/shop/${slug}`);
    await expect(page.getByRole("heading", { name })).toBeVisible();
    await expect(page.getByText("40.00 TRY")).toBeVisible();
    await expect(page.getByRole("link", { name: "M", exact: true })).toHaveAttribute(
      "aria-current",
      "true",
    );
    await expect(page.locator('input[name="variant"]')).not.toHaveCount(0);

    await page.getByRole("link", { name: "S", exact: true }).click();
    await expect(page.getByText(text("website.shop.unavailable"))).toBeVisible();
    await expect(page.getByRole("button", { name: text("website.shop.add") })).toHaveCount(0);
    await expect(page.locator('input[name="variant"]')).toHaveCount(0);

    await page.getByRole("link", { name: "M", exact: true }).click();
    await expect(page.getByText("40.00 TRY")).toBeVisible();
    await page.getByRole("button", { name: text("website.shop.add") }).click();
    await expect(page.getByText(`${name} · M`)).toBeVisible();

    await page.locator('input[name="address_name"]').fill("Ada Walk");
    await page.locator('input[name="address_line"]').fill("1 Bench Street");
    await page.locator('input[name="city"]').fill("Ankara");
    await page.locator('input[name="country"]').fill("TR");
    await page.locator('input[name="zip"]').fill("06000");
    await page.locator('select[name="method"]').selectOption({ label: methodName });
    await page.locator('input[name="distance"]').check();
    await page.locator('input[name="preliminary"]').check();
    await page.locator('input[name="email"]').fill(`pay-${stamp}@example.com`);
    await page.locator('select[name="provider"]').selectOption("transfer");
    await page.getByRole("button", { name: text("website.cart.pay") }).click();

    const sentence = text("website.cart.placed");
    const parts = sentence.split("{id}");
    const before = parts[0] ?? "";
    const after = parts[1] ?? "";
    const escape = (part: string) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    await expect(page.getByText(new RegExp(escape(before) + "\\S+" + escape(after)))).toBeVisible();
  });
}
