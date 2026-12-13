import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Report requests (spec 038): a person asks for a report; a leader opens it,
// answers with a note and a file; the request says it is answered and the
// file is taken away. Who else may decide, the notices and the once-only
// rule are `platform/tests/report_requests.rs`. Walked at a phone's width and
// a laptop's.

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a report is asked for and answered with a file (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const title = `Samples by customer ${unique()}`;

    // Asked.
    await menu(page, text("reports.nav.mine"));
    await expect(page.getByRole("heading", { name: text("reports.title.mine"), level: 1 })).toBeVisible();
    await page.getByRole("button", { name: text("reports.action.ask"), exact: true }).click();
    const asking = page.getByRole("dialog");
    await asking.getByLabel(text("reports.field.title"), { exact: true }).fill(title);
    await asking.getByLabel(text("reports.field.need"), { exact: true }).fill("How many samples each customer sent");
    await asking.getByRole("button", { name: text("reports.action.ask"), exact: true }).click();
    await expect(page.getByText(text("reports.asked"))).toBeVisible();
    const row = page.getByRole("row").filter({ hasText: title });
    await expect(row.getByText(text("reports.state.pending"), { exact: true })).toBeVisible();

    // Answered, by a leader, from the list of every request.
    await menu(page, text("reports.nav.requests"));
    await page.getByRole("cell", { name: title }).click();
    await expect(page.getByRole("heading", { name: title, level: 1 })).toBeVisible();
    await page.getByRole("button", { name: text("reports.action.fulfil"), exact: true }).click();
    const answering = page.getByRole("dialog");
    await answering.getByLabel(text("reports.field.answer"), { exact: true }).fill("By month, attached");
    await answering
      .getByLabel(text("reports.field.file"), { exact: true })
      .setInputFiles("tests/fixtures/one-partner.csv");
    await expect(answering.getByText("one-partner.csv")).toBeVisible();
    await answering.getByRole("button", { name: text("reports.action.fulfil"), exact: true }).click();
    await expect(page.getByText(text("reports.fulfilled"))).toBeVisible();
    await expect(page.getByText(text("reports.state.fulfilled"), { exact: true }).first()).toBeVisible();
    // Answered once: no form to answer it again.
    await expect(page.getByRole("button", { name: text("reports.action.refuse"), exact: true })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`report-request-${name}.png`), fullPage: true });

    // The file, taken away.
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: text("reports.action.download"), exact: true }).click();
    expect((await download).suggestedFilename()).toBe("one-partner.csv");
  });
}
