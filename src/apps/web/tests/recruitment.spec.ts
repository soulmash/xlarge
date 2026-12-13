import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Recruitment (spec 119), walked at a phone's width and a laptop's and
// photographed: an opening for one written, an applicant added on it, moved
// to the last stage one at a time and hired, the opening closed by the hire;
// the stages opened. Rejection, the keeping sweep, the stages' order and two
// hires at once are `recruitment/tests/rules.rs` and `just rehearse hires`.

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
  test(`an opening, an applicant moved on and hired (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // An opening for one.
    await menu(page, text("recruitment.nav.openings"));
    await page.getByRole("button", { name: text("recruitment.action.create_opening"), exact: true }).click();
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("recruitment.field.title"), { exact: true }).fill(`Technician ${stamp}`);
    await writing.getByLabel(text("recruitment.field.sought"), { exact: true }).fill("1");
    await writing.getByRole("button", { name: text("recruitment.action.create_opening"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("recruitment.state.open"))).toBeVisible();

    // An applicant on it.
    await page.getByRole("button", { name: text("recruitment.action.add_applicant"), exact: true }).click();
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("recruitment.field.name"), { exact: true }).fill(`Grace ${stamp}`);
    await adding.getByLabel(text("recruitment.field.email"), { exact: true }).fill(`grace.${stamp}@example.com`);
    await adding.getByRole("button", { name: text("recruitment.action.add_applicant"), exact: true }).click();
    await expect(page.getByRole("heading", { name: `Grace ${stamp}` })).toBeVisible();

    // Moved on one stage at a time, then hired.
    for (const stage of ["screening", "interview", "offer"]) {
      await page.getByRole("button", { name: text("recruitment.action.advance"), exact: true }).click();
      await expect(page.getByText(text(`recruitment.stage.${stage}`), { exact: true }).first()).toBeVisible();
    }
    await fits();
    await page.getByRole("button", { name: text("recruitment.action.hire"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByText(text("recruitment.stage.hired"), { exact: true }).first()).toBeVisible();
    await expect(page.getByRole("button", { name: text("recruitment.action.hire"), exact: true })).toHaveCount(0);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`applicant-${name}.png`), fullPage: true });

    // The opening closed itself.
    await menu(page, text("recruitment.nav.openings"));
    const filter = page.getByRole("combobox", { name: text("recruitment.field.state"), exact: true });
    await filter.selectOption({ label: text("recruitment.state.all") });
    await page.getByRole("button", { name: text("recruitment.action.show"), exact: true }).click();
    const row = page.getByRole("row").filter({ hasText: `Technician ${stamp}` });
    await expect(row.getByText(text("recruitment.state.closed"), { exact: true })).toBeVisible();
    await fits();

    await menu(page, text("recruitment.nav.stages"));
    await expect(page.getByRole("cell", { name: text("recruitment.stage.interview"), exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`stages-${name}.png`), fullPage: true });
  });
}
