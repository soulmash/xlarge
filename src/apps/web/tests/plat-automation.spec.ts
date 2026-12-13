import { expect, test, type Page } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// An automation rule that fires when an activity is created (spec 178).
// The rule is saved through the same action door the client uses, then one
// matching to-do is scheduled and one that does not match. Only the match
// is queued as mail.

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
  return response.json();
}

test("an automation rule fires when a matching record is created", async ({ page }) => {
  const token = await signIn(page);
  await labels(page);
  const stamp = unique();
  const subject = `Noted ${stamp}`;

  await call(page, token, "automation.put", {
    name: `On create ${stamp}`,
    model: "activity",
    when: "created",
    filterField: "summary",
    filterEquals: stamp,
    actions: [
      {
        kind: "mail",
        address: "dev@localhost",
        subject,
        body: "A matching to-do was created.",
      },
    ],
  });

  await call(page, token, "activities.schedule", {
    type: "todo",
    summary: stamp,
    dueOn: "2026-11-14",
  });
  await call(page, token, "activities.schedule", {
    type: "todo",
    summary: `Other ${stamp}`,
    dueOn: "2026-11-14",
  });

  const listed = await call(page, token, "mail.list", { limit: 50 });
  const rows = Array.isArray(listed.rows) ? listed.rows : [];
  const sent = rows.filter(
    (row) =>
      row !== null &&
      typeof row === "object" &&
      (row as { title?: unknown }).title === subject &&
      (row as { kind?: unknown }).kind === "automation",
  );
  expect(sent).toHaveLength(1);
});
