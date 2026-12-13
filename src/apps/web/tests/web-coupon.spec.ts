import { expect, test } from "@playwright/test";
import { must, openWalk, publishGoods } from "./web-walk";

// A loyalty code lowers the cart. A code the shop does not know is said so.

test("a visitor applies a coupon and is told when the code is unknown", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const name = `Walk flask ${stamp}`;
  const goods = await publishGoods(call, stamp, name, 10000);
  const programCode = `P${stamp}`.slice(0, 16);
  const code = `K${stamp}`.slice(0, 16);
  const program = await must(
    await call("loyalty.add_program", {
      code: programCode,
      name: `Walk ten ${stamp}`,
      kind: "discount",
      percent: "10",
    }),
    "loyalty.add_program",
  );
  await must(
    await call("loyalty.issue_code", { code, program: program.id, percent: "10", singleUse: true }),
    "loyalty.issue_code",
  );

  await page.goto(`${origin}/shop/${goods.slug}`);
  await page.getByRole("button", { name: text("website.shop.add") }).click();
  await page.locator('input[name="coupon"]').fill("NO-SUCH-CODE");
  await page.getByRole("button", { name: text("website.cart.pay") }).click();
  await expect(page.getByText(text("website.coupon.unknown"))).toBeVisible();

  await page.locator('input[name="coupon"]').fill(code);
  await page.getByRole("button", { name: text("website.cart.pay") }).click();
  await expect(page.getByText(`${text("website.cart.discount")} 10.00 TRY`)).toBeVisible();
  await expect(page.getByText(`${text("website.cart.total")} 90.00 TRY`)).toBeVisible();
});
