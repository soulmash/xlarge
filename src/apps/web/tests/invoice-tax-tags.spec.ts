import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// From a chosen day, one stored declaration tag becomes another (spec 196).

test("a person rewrites a stored tax tag from a chosen day", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const tag = unique();
  const oldTag = `e${tag}`.slice(0, 40);
  const newTag = `y${tag}`.slice(0, 40);

  await openEntry(page, text("invoice.nav.invoices"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { level: 1, name: text("invoice.title.invoices"), exact: true }),
  ).toBeVisible();
  await screen
    .getByRole("button", { name: text("invoice.action.rewrite_tax_tags"), exact: true })
    .click();
  const dialog = page.getByRole("dialog", {
    name: text("invoice.action.rewrite_tax_tags"),
    exact: true,
  });
  await dialog.getByLabel(text("invoice.field.tag_from"), { exact: true }).fill("2026-01-01");
  await dialog.getByLabel(text("invoice.field.old_tag"), { exact: true }).fill(oldTag);
  await dialog.getByLabel(text("invoice.field.new_tag"), { exact: true }).fill(newTag);
  const saved = page.waitForResponse(
    (response) =>
      response.request().method() === "POST" &&
      (response.request().postData() ?? "").includes("invoice.rewrite_tax_tags"),
  );
  await dialog
    .getByRole("button", { name: text("invoice.action.rewrite_tax_tags"), exact: true })
    .click();
  const response = await saved;
  expect(response.ok(), await response.text()).toBeTruthy();
  const body = await response.json();
  expect(body.fromOn).toBe("2026-01-01");
  expect(body.oldTag).toBe(oldTag);
  expect(body.newTag).toBe(newTag);
  expect(body.lines).toBe(0);
  await expect(dialog).toBeHidden();
});
