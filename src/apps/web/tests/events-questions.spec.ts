import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Questions on an event (spec 190): the organiser adds one while it is open,
// and the screen offers the export of the answers stored on registrations.

test("a question is added on the event and the answers can be exported", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const title = `Questions ${stamp}`;

  await openEntry(page, text("company_events.nav.events"));
  await page.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
  const writing = page.getByRole("dialog");
  await writing.getByLabel(text("company_events.field.title"), { exact: true }).fill(title);
  await writing.getByLabel(text("company_events.field.starts_at"), { exact: true }).fill("2026-12-01T09:30");
  await writing.getByRole("button", { name: text("company_events.action.create"), exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: title })).toBeVisible();

  await page.getByLabel(text("company_events.field.prompt"), { exact: true }).fill("Which meal?");
  await page
    .getByRole("combobox", { name: text("company_events.field.question_kind"), exact: true })
    .selectOption({ label: text("company_events.question_kind.one") });
  await page
    .getByRole("combobox", { name: text("company_events.field.question_scope"), exact: true })
    .selectOption({ label: text("company_events.question_scope.attendee") });
  await page.getByLabel(text("company_events.field.choices"), { exact: true }).fill("Meat, Vegetarian");
  await page.getByRole("button", { name: text("company_events.action.add_question"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: "Which meal?" })).toBeVisible();
  await expect(
    page.getByRole("button", { name: text("company_events.action.export_answers"), exact: true }),
  ).toBeVisible();
});
