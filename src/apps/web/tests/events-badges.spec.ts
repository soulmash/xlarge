import { expect, test } from "@playwright/test";
import { openEntry } from "./session";
import { must, openWalk } from "./web-walk";

// Badges (spec 190): print-all lists a confirmed attendee, and one badge
// takes the company printed on it.

test("badges list a confirmed attendee and one badge takes a company", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const title = `Badges ${stamp}`;
  const made = await must(
    await call("company_events.create", { title, startsAt: "2026-12-01T09:30" }),
    "company_events.create",
  );
  const ticket = await must(
    await call("company_events.create_ticket", {
      event: made.id,
      name: `Day ${stamp}`,
      priceKurus: 0,
      seatLimit: 5,
    }),
    "company_events.create_ticket",
  );

  await page.goto(`${origin}/events/${made.id}`);
  await page.locator('input[name="name"]').fill(`Ada ${stamp}`);
  await page.locator('input[name="email"]').fill(`ada-${stamp}@example.com`);
  await page.locator('select[name="ticket"]').selectOption(ticket.id);
  await page.getByRole("button", { name: text("website.event.register") }).click();
  await expect(page.getByText(text("website.event.confirmed"))).toBeVisible();

  await page.goto("/");
  await openEntry(page, text("company_events.nav.events"));
  await page.getByText(title, { exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();
  await page.getByRole("main").getByRole("button", { name: text("company_events.action.badges"), exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: text("company_events.title.badges") })).toBeVisible();
  await expect(page.getByRole("row").filter({ hasText: `Ada ${stamp}` })).toBeVisible();
  await expect(
    page.getByRole("button", { name: text("company_events.action.print_badges"), exact: true }),
  ).toBeVisible();

  await page.getByRole("row").filter({ hasText: `Ada ${stamp}` }).click();
  await expect(page.getByRole("heading", { level: 1, name: text("company_events.title.badge") })).toBeVisible();
  await page.getByLabel(text("company_events.field.company"), { exact: true }).fill("Northwind");
  await page.getByRole("button", { name: text("company_events.action.set_company"), exact: true }).click();
  await expect(page.getByRole("cell", { name: "Northwind", exact: true })).toBeVisible();
  await expect(
    page.getByRole("button", { name: text("company_events.action.print_badge"), exact: true }),
  ).toBeVisible();
});
