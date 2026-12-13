import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// A tree of document folders (spec 178). The parent is the other folder's id,
// so the child nests, a collapse hides it, and the flat list shows it again.
// Nothing is fetched when the tree folds.

test("a folder tree expands and collapses the rows already listed", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const parent = `Parent ${stamp}`;
  const child = `Child ${stamp}`;

  await openEntry(page, text("documents.nav.folders"));
  await expect(page.getByRole("heading", { name: text("documents.title.folders") })).toBeVisible();

  await page.getByRole("button", { name: text("documents.action.add_folder"), exact: true }).click();
  const first = page.getByRole("dialog");
  await first.getByLabel(text("documents.field.folder_name"), { exact: true }).fill(parent);
  await first.getByRole("button", { name: text("documents.action.add_folder"), exact: true }).click();
  await expect(page.getByRole("heading", { name: parent })).toBeVisible();
  await page.getByRole("link", { name: text("documents.nav.folders"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: parent })).toBeVisible();

  await page.getByRole("button", { name: text("documents.action.add_folder"), exact: true }).click();
  const second = page.getByRole("dialog");
  await second.getByLabel(text("documents.field.folder_name"), { exact: true }).fill(child);
  await second.getByRole("combobox", { name: text("documents.field.parent") }).selectOption({ label: parent });
  await second.getByRole("button", { name: text("documents.action.add_folder"), exact: true }).click();
  await expect(page.getByRole("heading", { name: child })).toBeVisible();
  await page.getByRole("link", { name: text("documents.nav.folders"), exact: true }).click();

  const parentRow = page.getByRole("row").filter({ hasText: parent });
  const childRow = page.getByRole("row").filter({ hasText: child });
  await expect(childRow).toBeVisible();
  await expect(page.getByRole("button", { name: text("list.tree"), exact: true })).toBeVisible();

  await parentRow.getByRole("button", { name: text("list.collapse"), exact: true }).click();
  await expect(childRow).toHaveCount(0);
  await parentRow.getByRole("button", { name: text("list.expand"), exact: true }).click();
  await expect(childRow).toBeVisible();

  await page.getByRole("button", { name: text("list.rows"), exact: true }).click();
  await expect(childRow).toBeVisible();
  await expect(parentRow.getByRole("button", { name: text("list.collapse") })).toHaveCount(0);
});

// A parent row hides its child. Both codes share `stamp`, so a search puts
// the two of them on the page the tree is drawn from.
async function nests(
  page: Page,
  text: (code: string) => string,
  stamp: string,
  parent: string,
  child: string,
): Promise<void> {
  const narrowed = page.waitForResponse(
    (response) =>
      response.url().includes("/api/v1/action") &&
      (response.request().postData() ?? "").includes(`"query":"${stamp}"`),
  );
  await page.getByRole("searchbox", { name: text("list.search") }).fill(stamp);
  await narrowed;
  // The child's row names its parent too — the register shows the parent's
  // code in its own column, and a place's path starts with it — so the parent's
  // row is the one that shows the parent and not the child.
  const parentRow = page
    .getByRole("row")
    .filter({ hasText: parent })
    .filter({ hasNotText: child });
  const childRow = page.getByRole("row").filter({ hasText: child });
  await expect(childRow).toBeVisible();
  await expect(page.getByRole("button", { name: text("list.tree"), exact: true })).toBeVisible();
  await parentRow.getByRole("button", { name: text("list.collapse"), exact: true }).click();
  await expect(childRow).toHaveCount(0);
  await parentRow.getByRole("button", { name: text("list.expand"), exact: true }).click();
  await expect(childRow).toBeVisible();
  await page.getByRole("button", { name: text("list.rows"), exact: true }).click();
  await expect(childRow).toBeVisible();
  await expect(parentRow.getByRole("button", { name: text("list.collapse") })).toHaveCount(0);
}

test("an instrument nests under the asset it is part of", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const parent = `P${stamp}`;
  const child = `C${stamp}`;

  await openEntry(page, text("equipment.nav.equipment"));
  await expect(page.getByRole("heading", { name: text("equipment.title.list") })).toBeVisible();

  await page.getByRole("button", { name: text("equipment.action.create"), exact: true }).click();
  await expect(page.getByRole("heading", { name: text("equipment.title.form") })).toBeVisible();
  await page.getByLabel(text("equipment.field.code"), { exact: true }).fill(parent);
  await page.getByLabel(text("equipment.field.name"), { exact: true }).fill(parent);
  await page.getByRole("button", { name: text("action.save"), exact: true }).click();
  await expect(page.getByRole("heading", { name: text("equipment.title.list") })).toBeVisible();

  await page.getByRole("button", { name: text("equipment.action.create"), exact: true }).click();
  await page.getByLabel(text("equipment.field.code"), { exact: true }).fill(child);
  await page.getByLabel(text("equipment.field.name"), { exact: true }).fill(child);
  const parentBox = page.getByRole("combobox", { name: text("equipment.field.parent") });
  const picker = parentBox.locator("xpath=ancestor::div[contains(@class,'gap-1.5')][1]");
  const search = picker.getByRole("searchbox", { name: text("picker.search") });
  if (await search.isVisible()) {
    await search.fill(parent);
    await expect(parentBox.locator("option", { hasText: parent })).toHaveCount(1);
  }
  await parentBox.selectOption({ label: parent });
  await page.getByRole("button", { name: text("action.save"), exact: true }).click();
  await expect(page.getByRole("heading", { name: text("equipment.title.list") })).toBeVisible();

  await nests(page, text, stamp, parent, child);
});

test("a place nests under the place it is inside", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const parent = `P${stamp}`;
  const child = `C${stamp}`;

  await openEntry(page, text("stock.nav.places"));
  await expect(page.getByRole("heading", { name: text("stock.title.places") })).toBeVisible();

  async function add(code: string, inside?: string): Promise<void> {
    await page.getByRole("button", { name: text("stock.action.add_place"), exact: true }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel(text("stock.field.code"), { exact: true }).fill(code);
    await dialog.getByLabel(text("stock.field.name"), { exact: true }).fill(code);
    if (inside) {
      const parentBox = dialog.getByRole("combobox", { name: text("stock.field.inside") });
      const picker = parentBox.locator("xpath=ancestor::div[contains(@class,'gap-1.5')][1]");
      const search = picker.getByRole("searchbox", { name: text("picker.search") });
      if (await search.isVisible()) {
        await search.fill(inside);
        await expect(parentBox.locator("option", { hasText: inside })).toHaveCount(1);
      }
      await parentBox.selectOption({ label: inside });
    }
    await dialog.getByRole("button", { name: text("stock.action.add_place"), exact: true }).click();
    await expect(dialog).toBeHidden();
  }

  await add(parent);
  await add(child, parent);
  await nests(page, text, stamp, parent, child);
});
