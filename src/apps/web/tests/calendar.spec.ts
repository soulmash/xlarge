import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, revealEntry, signIn, unique } from "./session";

// Teams, events and the one calendar (spec 111), walked at a phone's width
// and a laptop's and photographed: a team made with its lead, an event
// written and answered, and the event found on the month, which opens it.
// Every module's dates on one month, what a narrowed person sees and a module
// that fails are `calendar_walks.rs` and `platform/tests/calendar.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** A day two days on, and whether it falls in another month than today. */
function soon(): { day: string; nextMonth: boolean } {
  const now = new Date();
  const then = new Date(now.getTime() + 2 * 24 * 60 * 60 * 1000);
  const day = `${then.getFullYear()}-${String(then.getMonth() + 1).padStart(2, "0")}-${String(then.getDate()).padStart(2, "0")}`;
  return { day, nextMonth: then.getMonth() !== now.getMonth() };
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a team, an event answered, and the month that shows it (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // A team, with its lead.
    await menu(page, text("teams.nav.teams"));
    await page.getByRole("button", { name: text("teams.action.create"), exact: true }).click();
    const making = page.getByRole("dialog");
    const team = `Night shift ${stamp}`;
    await making.getByLabel(text("teams.field.name"), { exact: true }).fill(team);
    await making
      .getByRole("combobox", { name: text("teams.field.lead"), exact: true })
      .selectOption({ label: DEVELOPER_EMAIL });
    await making.getByRole("button", { name: text("teams.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: team })).toBeVisible();
    await fits();

    // An event two days on, answered.
    const { day, nextMonth } = soon();
    await menu(page, text("company_events.nav.events"));
    await page.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
    const writing = page.getByRole("dialog");
    const title = `Briefing ${stamp}`;
    await writing.getByLabel(text("company_events.field.title"), { exact: true }).fill(title);
    await writing.getByLabel(text("company_events.field.starts_at"), { exact: true }).fill(`${day}T09:30`);
    await writing.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
    await page.getByLabel(text("company_events.field.i_am_coming"), { exact: true }).check();
    await page.getByRole("button", { name: text("company_events.action.answer"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: DEVELOPER_EMAIL.split("@")[0] ?? "" }).first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`event-${name}.png`), fullPage: true });

    // On the month, as a grid on a laptop and a list on a phone; it opens the
    // event.
    await menu(page, text("calendar.nav.month"));
    if (nextMonth) await page.getByRole("button", { name: text("calendar.action.next"), exact: true }).click();
    const item = page.getByRole("button", { name: new RegExp(title) }).filter({ visible: true });
    await expect(item.first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`month-${name}.png`), fullPage: true });
    await item.first().click();
    await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  });
}
