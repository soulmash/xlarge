import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unique } from "./session";

// Meters (spec 034). On an instrument's screen a reading is recorded; one
// lower than the last is refused in words; a wrong one is struck out with
// why, and the honest one after it is taken. Walked at a phone's width and a
// laptop's, and photographed.

async function record(page: Page, value: string): Promise<void> {
  const text = await labels(page);
  await press(page.getByRole("button", { name: text("equipment.action.record_reading"), exact: true }).first());
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(text("equipment.field.reading")).fill(value);
  await dialog.getByRole("button", { name: text("equipment.action.record_reading"), exact: true }).click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a reading is recorded, a lower one refused, a wrong one struck out (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const code = `PUMP-${unique()}`;
    const made = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action: "equipment.create", context: { code, name: code, meterUnit: "hours" } },
    });
    expect(made.ok(), await made.text()).toBeTruthy();
    // Opened from the register, as a person opens it.
    const entry = page.getByRole("button", { name: text("equipment.nav.equipment"), exact: true });
    if (!(await entry.isVisible())) await revealEntry(page, entry, text("equipment.nav.equipment"));
    await entry.click();
    await page.getByPlaceholder(text("list.search")).fill(code);
    await page.getByRole("cell", { name: code, exact: true }).first().click();
    await expect(page.getByRole("heading", { name: text("equipment.title.readings") })).toBeVisible();

    await record(page, "1250");
    await expect(page.getByRole("cell", { name: /1[.,]?250/ }).first()).toBeVisible();
    await record(page, "9000");
    await record(page, "1300");
    // Refused in words, with the last reading in them.
    await expect(page.getByText(/9[.,]?000/).last()).toBeVisible();
    await page.keyboard.press("Escape");
    await page.getByRole("button", { name: text("equipment.action.strike_reading"), exact: true }).first().click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel(text("equipment.field.struck_why")).fill("A digit too many");
    await dialog.getByRole("button", { name: text("equipment.action.strike_reading"), exact: true }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
      .click();
    await expect(page.getByText("A digit too many")).toBeVisible();
    await record(page, "1300");
    await expect(page.getByRole("cell", { name: /1[.,]?300/ }).first()).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`meter-${name}.png`), fullPage: true });

    // Its line on the cost and reliability screen, worked out when asked.
    const reliability = page.getByRole("button", { name: text("equipment.nav.reliability"), exact: true });
    if (!(await reliability.isVisible())) await revealEntry(page, reliability);
    await reliability.click();
    await expect(page.getByRole("heading", { name: text("equipment.title.reliability") }).first()).toBeVisible();
    await expect(page.getByRole("cell", { name: code, exact: true }).first()).toBeVisible();
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: test.info().outputPath(`reliability-${name}.png`) });
  });
}
