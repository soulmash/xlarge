import { expect, test } from "@playwright/test";
import { labels, revealEntry } from "./session";
import { openWalk } from "./web-walk";

// Chat rules (spec 197). The side menu repeats the screen's words, so the
// screen is read from main.

async function menu(page: import("@playwright/test").Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

test("an admin saves a chat rule for one page", async ({ page }) => {
  const { text, stamp } = await openWalk(page);
  const path = `/w${stamp}`;

  await menu(page, text("livechat.nav.rules"));
  const rules = page.getByRole("main");
  await expect(
    rules.getByRole("heading", { level: 1, name: text("livechat.title.rules"), exact: true }),
  ).toBeVisible();
  await rules.getByLabel(text("livechat.field.path"), { exact: true }).fill(path);
  await rules.getByLabel(text("livechat.field.country"), { exact: true }).fill("TR");
  await rules.getByLabel(text("livechat.field.action"), { exact: true }).selectOption("hide");
  await rules.getByRole("button", { name: text("livechat.action.add_rule"), exact: true }).click();
  await expect(rules.getByText(path, { exact: true })).toBeVisible();
});
