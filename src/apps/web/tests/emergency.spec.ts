import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Emergencies (spec 126), walked at a phone's width and a laptop's and
// photographed: a fire plan written, a drill logged, the fire brigade put in
// the contact book, and the crisis centre opened from the menu with a
// figure's thresholds set. The next drill's day, the bell on the clock, each
// module's figure, a failing figure and two workspaces are
// `emergency/tests/rules.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a plan drilled, a contact kept and the crisis centre read (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // A fire plan, and a drill of it.
    const title = `Fire in the workshop ${stamp}`;
    await menu(page, text("emergency.nav.plans"));
    await page.getByRole("button", { name: text("emergency.action.create"), exact: true }).click();
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("emergency.field.title"), { exact: true }).fill(title);
    await writing.getByLabel(text("emergency.field.assembly_point"), { exact: true }).fill("The car park");
    await writing.getByRole("button", { name: text("emergency.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await page.getByRole("button", { name: text("emergency.action.add_drill"), exact: true }).click();
    const drilling = page.getByRole("dialog");
    await drilling.getByLabel(text("emergency.field.held_on"), { exact: true }).fill("2026-01-15");
    await drilling.getByLabel(text("emergency.field.participants"), { exact: true }).fill("24");
    await drilling.getByLabel(text("emergency.field.learnt"), { exact: true }).fill(`East door locked ${stamp}`);
    await drilling.getByRole("button", { name: text("emergency.action.add_drill"), exact: true }).click();
    await expect(page.getByRole("cell", { name: `East door locked ${stamp}`, exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`plan-${name}.png`), fullPage: true });

    // The fire brigade in the contact book.
    const brigade = `Fire brigade ${stamp}`;
    await menu(page, text("emergency.nav.contacts"));
    await page.getByRole("button", { name: text("emergency.action.add_contact"), exact: true }).click();
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("emergency.field.name"), { exact: true }).fill(brigade);
    await adding.getByLabel(text("emergency.field.phone"), { exact: true }).fill("112");
    await adding.getByRole("button", { name: text("emergency.action.add_contact"), exact: true }).click();
    await page.getByPlaceholder(text("list.search")).fill(stamp);
    await expect(page.getByRole("cell", { name: brigade, exact: true })).toBeVisible();
    await fits();

    // The crisis centre, from the menu; a figure's thresholds set.
    await menu(page, text("emergency.nav.board"));
    await expect(page.getByRole("cell", { name: text("emergency.figure.overdue_drills"), exact: true })).toBeVisible();
    await page.getByRole("button", { name: text("emergency.action.set_thresholds"), exact: true }).click();
    const setting = page.getByRole("dialog");
    await setting.getByLabel(text("emergency.field.amber"), { exact: true }).fill("1");
    await setting.getByLabel(text("emergency.field.red"), { exact: true }).fill("3");
    await setting.getByRole("button", { name: text("emergency.action.set_thresholds"), exact: true }).click();
    const row = page.getByRole("row").filter({ hasText: text("emergency.figure.overdue_drills") });
    await expect(row.getByRole("cell", { name: "3", exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`board-${name}.png`), fullPage: true });
  });
}
