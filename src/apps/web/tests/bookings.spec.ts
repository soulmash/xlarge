import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Bookings (spec 034). On an instrument's screen it is booked for a time
// typed where the workspace is; a booking over part of that time is refused in
// words; from the bookings screen the first is opened and cancelled, and its
// time is free again. Walked at a phone's width and a laptop's, and
// photographed.

/** A day this many days from now, as a date-and-time box writes it. */
function at(days: number, time: string): string {
  const day = new Date(Date.now() + days * 86_400_000);
  return `${day.toISOString().slice(0, 10)}T${time}`;
}

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function book(page: Page, from: string, to: string, purpose: string): Promise<void> {
  const text = await labels(page);
  await page.getByRole("button", { name: text("equipment.action.book"), exact: true }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(text("equipment.field.starts_at")).fill(from);
  await dialog.getByLabel(text("equipment.field.ends_at")).fill(to);
  await dialog.getByLabel(text("equipment.field.purpose")).fill(purpose);
  await dialog.getByRole("button", { name: text("equipment.action.book"), exact: true }).click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`an instrument is booked, an overlap refused, a booking cancelled (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const code = `HPLC-${stamp}`;
    const made = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action: "equipment.create", context: { code, name: code } },
    });
    expect(made.ok(), await made.text()).toBeTruthy();

    // From its own screen, opened from the register.
    await menu(page, text("equipment.nav.equipment"));
    await page.getByPlaceholder(text("list.search")).fill(code);
    await page.getByRole("cell", { name: code, exact: true }).first().click();
    await expect(page.getByRole("heading", { name: text("equipment.title.bookings") })).toBeVisible();
    const purpose = `Sample ${stamp}`;
    await book(page, at(3, "10:00"), at(3, "12:00"), purpose);
    await expect(page.getByRole("cell", { name: purpose })).toBeVisible();

    // Over part of that time: refused, in words, and nothing is kept.
    await book(page, at(3, "11:00"), at(3, "13:00"), `Another ${stamp}`);
    await expect(page.getByText(text("equipment.booking_overlaps"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`booking-refused-${name}.png`) });
    await page.keyboard.press("Escape");
    await expect(page.getByRole("cell", { name: `Another ${stamp}` })).toHaveCount(0);

    // On the bookings screen, the coming thirty days: opened and cancelled.
    await menu(page, text("equipment.nav.bookings"));
    await expect(page.getByRole("heading", { name: text("equipment.title.bookings") }).first()).toBeVisible();
    await page.getByPlaceholder(text("list.search")).fill(stamp);
    await page.getByRole("cell", { name: purpose }).click();
    await expect(page.getByRole("heading", { name: purpose })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`booking-${name}.png`) });
    await page.getByRole("button", { name: text("equipment.action.cancel_booking"), exact: true }).click();
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
      .click();
    await expect(page.getByText(text("equipment.booking_state.cancelled"), { exact: true })).toBeVisible();
    await expect(
      page.getByRole("button", { name: text("equipment.action.cancel_booking"), exact: true }),
    ).toHaveCount(0);

    // Its time is free again: the refused one now goes through, from the
    // bookings screen's own form, which names the instrument by its code.
    await menu(page, text("equipment.nav.bookings"));
    await page.getByRole("button", { name: text("equipment.action.book"), exact: true }).first().click();
    // The form's own heading first: the list behind it has a picker of the
    // same name, to narrow it.
    await expect(page.getByRole("heading", { name: text("equipment.title.booking_form") }).first()).toBeVisible();
    await page.getByRole("combobox", { name: text("equipment.field.equipment") }).selectOption({ label: code });
    await page.getByLabel(text("equipment.field.starts_at")).fill(at(3, "11:00"));
    await page.getByLabel(text("equipment.field.ends_at")).fill(at(3, "13:00"));
    await page.getByLabel(text("equipment.field.purpose")).fill(`Another ${stamp}`);
    await page.getByRole("button", { name: text("equipment.action.book"), exact: true }).last().click();
    await page.getByPlaceholder(text("list.search")).fill(stamp);
    await expect(page.getByRole("cell", { name: `Another ${stamp}` })).toBeVisible();
    await page.evaluate(() => window.scrollTo(0, 0));
    await page.screenshot({ path: test.info().outputPath(`bookings-${name}.png`) });
  });
}
