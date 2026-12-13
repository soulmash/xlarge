import { expect, test } from "@playwright/test";
import { WALK_TRANSFER_IBAN } from "./session";
import { must, openWalk, publishGoods } from "./web-walk";

// Checkout writes an order once the legal pages are published and the transfer is on.
// The order id is on the cart page.

test("a visitor checks out by transfer and sees the order", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const distance = `distance-${stamp}`;
  const preliminary = `preliminary-${stamp}`;
  for (const slug of [distance, preliminary]) {
    const created = await must(
      await call("website.create", { slug, title: slug }),
      "website.create",
    );
    await must(
      await call("website.update", { id: created.id, version: created.version, published: true }),
      "website.update",
    );
  }
  // Another walk may have saved the shop row first, including one that
  // only wrote the terms. An omitted terms field keeps whatever is there.
  let shopSaved = false;
  for (let version = 0; version < 8; version += 1) {
    const saved = await call("website.save_shop", {
      distanceSlug: distance,
      preliminarySlug: preliminary,
      version,
    });
    if (saved.ok) {
      shopSaved = true;
      break;
    }
    if (!saved.raw.includes("website.stale")) await must(saved, "website.save_shop");
  }
  expect(shopSaved, "website.save_shop stayed stale").toBeTruthy();
  // A transfer IBAN has to be a live bank account of that currency.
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
  // Another walk may have saved the same transfer already: then it is there.
  const transfer = await call("payment.save", {
    kind: "transfer",
    enabled: true,
    iban: WALK_TRANSFER_IBAN,
    currency: "TRY",
    version: 0,
  });
  if (!transfer.ok && !transfer.raw.includes("payment.stale")) {
    await must(transfer, "payment.save");
  }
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
  const name = `Walk flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);

  await page.goto(`${origin}/shop/${goods.slug}`);
  await page.getByRole("button", { name: text("website.shop.add") }).click();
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
