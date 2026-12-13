import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unfold, unique } from "./session";

// The platform's remaining screens (spec 133), walked at a phone's width and
// a laptop's and photographed: the number series and a count that cannot go
// back; a report sent on a schedule, written, paused and removed; a quote's
// own words in a language, written and taken away; a load that hands back
// its refused rows; and the report's layout opened for one language. What
// each one does is proved by the server's tests (`series.rs`,
// `report_schedule_walks.rs`, `imports.rs`, the sales rules).

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the platform's remaining screens (${name})`, async ({ page }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // The number series: every one with its next number; a count lower than
    // the next is refused, and nothing changes.
    await menu(page, text("series.nav.series"));
    await expect(page.getByText(text("series.text.list"))).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`series-${name}.png`), fullPage: true });
    await page.getByRole("row").nth(1).click();
    await expect(page.getByText(text("series.field.next_number")).first()).toBeVisible();
    const change = page.getByRole("button", { name: text("series.action.change"), exact: true });
    const raise = page.getByRole("button", { name: text("series.action.raise"), exact: true });
    // A series whose shape is the law's is only raised. One of the two is
    // drawn before either is asked about: asked too early, neither was, and
    // the walk waited three minutes for the wrong one.
    await expect(change.or(raise)).toBeVisible();
    const said = (await change.isVisible()) ? "series.action.change" : "series.action.raise";
    await (said === "series.action.change" ? change : raise).click();
    const changing = page.getByRole("dialog");
    await changing.getByLabel(text("series.field.next_count"), { exact: true }).fill("0");
    await changing.getByRole("button", { name: text(said), exact: true }).click();
    await expect(page.getByText(text("series.never_back"))).toBeVisible();
    await fits();
    await page.keyboard.press("Escape");

    // A report sent on a schedule: the partners' list every Monday at eight.
    const title = `Partners for the board ${stamp}`;
    await menu(page, text("reports.nav.schedules"));
    await expect(page.getByText(text("reports.text.schedules"))).toBeVisible();
    await press(page.getByRole("button", { name: text("reports.action.new_schedule"), exact: true }));
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("reports.field.schedule_title"), { exact: true }).fill(title);
    await writing.getByLabel(text("reports.field.screen")).first().selectOption({ label: text("partners.title.list") });
    await writing.getByLabel(text("reports.field.addresses"), { exact: true }).fill("board@example.com");
    await writing.getByRole("button", { name: text("reports.action.new_schedule"), exact: true }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(page.getByRole("cell", { name: title })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`schedules-${name}.png`), fullPage: true });
    await page.getByRole("cell", { name: title }).click();
    await press(page.getByRole("button", { name: text("reports.action.pause"), exact: true }));
    await expect(await unfold(page.getByRole("button", { name: text("reports.action.resume"), exact: true }))).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`schedule-${name}.png`), fullPage: true });
    await press(page.getByRole("button", { name: text("reports.action.remove_schedule"), exact: true }));
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
      .click();
    await expect(page.getByText(text("reports.text.schedules"))).toBeVisible();
    await expect(page.getByRole("cell", { name: title })).toHaveCount(0);

    // A quote's own closing words in German, written and taken away.
    const closing = `Zahlbar in 30 Tagen ${stamp}`;
    await menu(page, text("branding.nav.words"));
    await expect(page.getByText(text("branding.text.words"))).toBeVisible();
    await press(page.getByRole("button", { name: text("branding.action.write_words"), exact: true }));
    const words = page.getByRole("dialog");
    await words.getByLabel(text("branding.field.language")).selectOption("de");
    await words.getByLabel(text("branding.field.closing"), { exact: true }).fill(closing);
    await words.getByRole("button", { name: text("branding.action.write_words"), exact: true }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(page.getByRole("cell", { name: closing })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`words-${name}.png`), fullPage: true });
    await page.getByRole("cell", { name: closing }).click();
    await press(page.getByRole("button", { name: text("branding.action.change_words"), exact: true }));
    const emptying = page.getByRole("dialog");
    await emptying.getByLabel(text("branding.field.closing"), { exact: true }).fill("");
    await emptying.getByRole("button", { name: text("branding.action.change_words"), exact: true }).click();
    await expect(page.getByText(text("branding.text.words"))).toBeVisible();
    await expect(page.getByRole("cell", { name: closing })).toHaveCount(0);

    // A load asks whether to hand back the rows that do not go in.
    await menu(page, text("imports.nav.imports"));
    await press(page.getByRole("button", { name: text("imports.action.new"), exact: true }));
    await expect(page.getByLabel(text("imports.field.partial"))).toBeVisible();
    await fits();

  });
}
