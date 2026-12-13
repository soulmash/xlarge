import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique, valueBeside } from "./session";

// Meetings on a deal (spec 196): a meeting planned from the deal's own card,
// listed on that card, and its next one shown on the deal and in the deals
// list. The port and the rows behind it are `crm_walks.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(
    page.getByRole("button", { name: text("shell.account"), exact: true }),
  ).toBeVisible({ timeout: 15_000 });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}`, "x-xl-language": "tr" },
    data: { surfaceId: "", action, context },
  });
  const body = await response.text();
  expect(response.ok(), `${action}: ${body}`).toBeTruthy();
  return JSON.parse(body) as Record<string, unknown>;
}

test("a meeting is planned from a deal and its next one shows on the deal and the list", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const token = await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const meeting = `Kick-off ${stamp}`;
  const deal = `Meeting deal ${stamp}`;
  const ada = `ada-${stamp}@example.com`;
  await call(page, token, "identity.invite", { email: ada, name: `Ada ${stamp}`, role: "staff" });
  const partner = await call(page, token, "partners.create", {
    name: `Meeting customer ${stamp}`,
    kind: "customer",
  });
  await call(page, token, "crm.open_deal", {
    title: deal,
    partner: partner.id,
    amount: "100",
  });

  await menu(page, text("crm.nav.deals"));
  await expect(
    page.getByRole("heading", { level: 1, name: text("crm.title.deals"), exact: true }),
  ).toBeVisible();
  await page.getByRole("row").filter({ hasText: deal }).click();
  const main = page.getByRole("main");
  await expect(page.getByRole("heading", { level: 1, name: new RegExp(deal) })).toBeVisible();

  await main
    .getByRole("button", { name: text("crm.action.schedule_meeting"), exact: true })
    .click();
  const planning = page.getByRole("dialog");
  await planning.getByLabel(text("crm.field.meeting_title"), { exact: true }).fill(meeting);
  await planning.getByLabel(text("crm.field.meeting_starts_at"), { exact: true }).fill("2030-03-10T09:30");
  await planning.getByLabel(text("crm.field.meeting_ends_at"), { exact: true }).fill("2030-03-10T11:00");
  await planning.getByLabel(text("crm.field.attendees"), { exact: true }).fill(ada);
  await planning
    .getByRole("button", { name: text("crm.action.schedule_meeting"), exact: true })
    .click();
  await expect(planning).toBeHidden();

  // The deal lists its meeting, and its card carries the next one.
  const row = main.getByRole("row").filter({ hasText: meeting });
  await expect(row).toBeVisible();
  await expect(row).toContainText(ada);
  await expect(valueBeside(page, text("crm.field.next_meeting"))).toContainText(meeting);

  // The deals list (the pipeline) shows the same next meeting.
  await menu(page, text("crm.nav.deals"));
  await expect(
    page.getByRole("heading", { level: 1, name: text("crm.title.deals"), exact: true }),
  ).toBeVisible();
  const listed = page.getByRole("row").filter({ hasText: deal });
  await expect(listed).toBeVisible();
  await expect(listed).toContainText(meeting);
});
