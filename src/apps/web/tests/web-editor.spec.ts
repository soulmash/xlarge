import { expect, test } from "@playwright/test";
import { dropOnto, must, openWalk } from "./web-walk";

// The editor: drag a kind from the palette, drag a block, save, and reload.

test("an editor drags blocks from the palette, saves, and reloads", async ({ page }) => {
  const { token, stamp, origin, call } = await openWalk(page);
  const created = await must(
    await call("website.create", { slug: `edit-${stamp}`, title: `Edit ${stamp}` }),
    "website.create",
  );
  const heading = `Walk heading ${stamp}`;
  await page.setExtraHTTPHeaders({ authorization: `Bearer ${token}` });
  await page.goto(`${origin}/edit/${created.id}`);
  await expect(page.locator("[data-at='0']")).toBeVisible();

  await dropOnto(page, "[data-kind='heading']", "[data-at='0']");
  await page.locator('input[name="text_0"]').fill(heading);
  await dropOnto(page, "[data-kind='richText']", "[data-at='1']");
  await dropOnto(page, "[data-move='1']", "[data-at='0']");
  await page.locator('button[type="submit"][value="save"]').click();
  await expect(page.locator('input[name="text_1"]')).toHaveValue(heading);

  // Reload repeats the POST, which the server then calls stale. A fresh GET
  // is the page the editor saved.
  await page.goto(`${origin}/edit/${created.id}`);
  await expect(page.locator('input[name="kind_0"]')).toHaveValue("richText");
  await expect(page.locator('input[name="kind_1"]')).toHaveValue("heading");
  await expect(page.locator('input[name="text_1"]')).toHaveValue(heading);
});
