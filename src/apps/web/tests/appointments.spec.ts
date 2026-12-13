import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Appointments (spec 125), walked at a phone's width and a laptop's and
// photographed: a type written that customers may book; a customer, through
// their link, books one of its free times and cancels it; the staff book one
// for a customer and mark it done. The slot's capacity, one customer a slot,
// whoever takes it, the grid, another customer refused and two workspaces
// are `appointment/tests/rules.rs` and `just rehearse appointments`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  await openEntry(page, label);
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a type booked by a customer in the portal and by the staff (${name})`, async ({ page, browser }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async (on: Page) =>
      expect(await on.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const call = async (action: string, context: Record<string, unknown>) => {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
      return response.json();
    };
    const yes = (on: Page) =>
      on.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();

    // A type customers may book, every day from nine to five.
    const kind = `Drop-off ${stamp}`;
    await menu(page, text("appointment.nav.types"));
    await page.getByRole("button", { name: text("appointment.action.create_type"), exact: true }).click();
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("appointment.field.name"), { exact: true }).fill(kind);
    await writing.getByLabel(text("appointment.field.minutes"), { exact: true }).fill("30");
    await writing.getByLabel(text("appointment.field.capacity"), { exact: true }).fill("2");
    await writing.getByLabel(text("appointment.field.weekdays"), { exact: true }).fill("1-7");
    await writing.getByLabel(text("appointment.field.opens"), { exact: true }).fill("09:00");
    await writing.getByLabel(text("appointment.field.closes"), { exact: true }).fill("17:00");
    await writing.getByLabel(text("appointment.field.bookable"), { exact: true }).check();
    await writing.getByRole("button", { name: text("appointment.action.create_type"), exact: true }).click();
    // Its own screen, with today's times.
    await expect(page.getByRole("heading", { name: kind })).toBeVisible();
    await expect(page.getByRole("cell", { name: "09:00", exact: true })).toBeVisible();
    await fits(page);
    // The owner lets customers book, and cancel up to the time itself.
    const settings = await call("appointment.settings", {});
    await call("appointment.set_settings", { version: settings.version, portalOn: true, cancelHours: 0 });

    // A customer books one of its free times through their link, and cancels it.
    const partner = await call("partners.create", { name: `Visitor ${stamp}`, kind: "customer" });
    const issued = await call("customer_portal.issue", { partner: partner.id });
    const stranger = await browser.newContext({ viewport: { width, height } });
    const customer = await stranger.newPage();
    await customer.goto(issued.secretLink);
    await expect(customer.getByRole("heading", { name: text("customer_portal.title.home") })).toBeVisible({
      timeout: 15_000,
    });
    await menu(customer, text("appointment.nav.portal_book"));
    await customer.getByPlaceholder(text("list.search")).fill(stamp);
    await customer.getByRole("cell", { name: kind, exact: true }).first().click();
    await customer.getByRole("button", { name: text("appointment.action.portal_book"), exact: true }).click();
    await yes(customer);
    await expect(customer.getByText(text("appointment.state.booked"), { exact: true }).first()).toBeVisible();
    await fits(customer);
    await customer.screenshot({ path: test.info().outputPath(`portal-${name}.png`), fullPage: true });
    await customer.getByRole("button", { name: text("appointment.action.portal_cancel"), exact: true }).click();
    await yes(customer);
    await expect(customer.getByText(text("appointment.state.cancelled"), { exact: true }).first()).toBeVisible();
    await menu(customer, text("appointment.nav.portal_appointments"));
    await expect(customer.getByRole("cell", { name: kind, exact: true })).toBeVisible();
    await stranger.close();

    // The staff book one for the customer and mark it done.
    await menu(page, text("appointment.nav.appointments"));
    await page.getByRole("button", { name: text("appointment.action.create"), exact: true }).click();
    const booking = page.getByRole("dialog");
    await booking
      .getByRole("combobox", { name: text("appointment.field.type"), exact: true })
      .selectOption({ label: kind });
    await booking
      .getByRole("combobox", { name: text("appointment.field.partner"), exact: true })
      .selectOption({ label: `Visitor ${stamp}` });
    await booking.getByLabel(text("appointment.field.starts_at"), { exact: true }).fill("2030-01-10T09:30");
    await booking.getByRole("button", { name: text("appointment.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { name: kind })).toBeVisible();
    await page.getByRole("button", { name: text("appointment.action.done"), exact: true }).click();
    await expect(page.getByText(text("appointment.state.done"), { exact: true }).first()).toBeVisible();
    await fits(page);
    await page.screenshot({ path: test.info().outputPath(`appointment-${name}.png`), fullPage: true });
  });
}
