import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Event types and the events board (spec 190): a type with default tickets
// is made from its screen, and a new event made from it lands on the board
// as new.

test("an event type is made and an event from it opens on the board", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const typeName = `Conference ${stamp}`;
  const eventTitle = `Autumn ${stamp}`;

  await openEntry(page, text("company_events.nav.types"));
  await expect(page.getByRole("heading", { name: text("company_events.title.types") })).toBeVisible();
  await page.getByRole("button", { name: text("company_events.action.create_type") }).click();
  const making = page.getByRole("dialog");
  await making.getByLabel(text("company_events.field.title"), { exact: true }).fill(typeName);
  await making.getByLabel(text("company_events.field.seat_limit"), { exact: true }).fill("80");
  await making.getByRole("button", { name: text("company_events.action.create_type"), exact: true }).click();
  await expect(page.getByText(typeName)).toBeVisible();

  await openEntry(page, text("company_events.nav.events"));
  await expect(page.getByRole("heading", { name: text("company_events.title.list") })).toBeVisible();
  await expect(page.getByRole("heading", { name: text("company_events.state.new"), exact: true })).toBeVisible();
  await page.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
  const writing = page.getByRole("dialog");
  await writing.getByLabel(text("company_events.field.title"), { exact: true }).fill(eventTitle);
  await writing.getByLabel(text("company_events.field.starts_at"), { exact: true }).fill("2026-12-01T09:30");
  await writing.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: eventTitle })).toBeVisible();
  await expect(page.getByText(text("company_events.state.new")).first()).toBeVisible();
});
