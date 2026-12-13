import { expect, test } from "@playwright/test";
import { must, openWalk } from "./web-walk";

// A member's public page is on only while they say so. Off is the same missing page.

test("a member's public profile is on, then off", async ({ page }) => {
  const { text, origin, call } = await openWalk(page);
  const on = await must(
    await call("website.profile_set", { published: true }),
    "website.profile_set",
  );

  await page.goto(`${origin}/members/${on.id}`);
  await expect(page.getByRole("heading", { name: "Developer" })).toBeVisible();

  await must(
    await call("website.profile_set", { published: false, version: on.version }),
    "website.profile_set",
  );
  const missing = await page.goto(`${origin}/members/${on.id}`);
  expect(missing?.status()).toBe(404);
  await expect(page.getByRole("heading", { name: text("site.missing.title") })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Developer" })).toHaveCount(0);
});
