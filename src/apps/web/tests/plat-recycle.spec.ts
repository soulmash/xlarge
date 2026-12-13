import { expect, test, type Page } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// A recycle rule's dry run (spec 178). A past calendar event matches a rule
// that would archive it. The preview names it, and the event is still there
// because the dry run writes nothing.

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<unknown> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
  return response.json();
}

test("a recycle dry run names an old event and leaves it in place", async ({ page }) => {
  const token = await signIn(page);
  await labels(page);
  const title = `Old hour ${unique()}`;

  const made = (await call(page, token, "meetings.add_event", {
    title,
    startsAt: "2020-01-01T09:00",
    endsAt: "2020-01-01T10:00",
  })) as { id?: string };
  expect(typeof made.id).toBe("string");
  const id = String(made.id);

  const rule = (await call(page, token, "platform.save_recycle", {
    table: "calendar_event",
    timeField: "starts_at",
    days: 1,
    mode: "archive",
  })) as { id?: string };
  expect(typeof rule.id).toBe("string");

  const preview = (await call(page, token, "platform.recycle_preview", {
    id: rule.id,
  })) as { ids?: string[]; count?: number };
  expect(preview.ids ?? []).toContain(id);
  expect(preview.count ?? 0).toBeGreaterThanOrEqual(1);

  const events = (await call(page, token, "meetings.events", {
    from: "2020-01-01",
    to: "2020-01-02",
  })) as { id?: string; title?: string }[];
  expect(Array.isArray(events)).toBeTruthy();
  expect(events.some((row) => row.id === id && row.title === title)).toBeTruthy();
});
