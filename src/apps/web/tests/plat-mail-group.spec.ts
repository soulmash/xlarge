import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, signIn, unique } from "./session";

// A moderated mail group (spec 178). A post from outside waits for a named
// moderator, who approves it; the members then receive it and the sender is
// told the decision. The signed-in account is the moderator here.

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

test("a moderated post waits and a moderator approves it", async ({ page }) => {
  const token = await signIn(page);
  await labels(page);
  const stamp = unique();
  const sender = `writer-${stamp}@example.com`;

  const saved = await call(page, token, "mail.save_group", {
    name: `Moderated ${stamp}`,
    members: [`one-${stamp}@example.com`, `two-${stamp}@example.com`],
    moderated: true,
    acceptsOutside: true,
    moderators: [DEVELOPER_EMAIL],
  });
  expect(typeof saved.id).toBe("string");

  const posted = await call(page, token, "mail.post_group", {
    id: saved.id,
    sender,
    subject: `Held ${stamp}`,
    body: "A note for the list.",
  });
  expect(posted.waiting).toBe(true);
  expect(posted.queued).toBe(0);

  const waiting = await call(page, token, "mail.group_posts", {});
  const held = (waiting.items as Array<{ id: string; state: string; sender: string }>).find(
    (row) => row.id === posted.id,
  );
  expect(held?.state).toBe("waiting");
  expect(held?.sender).toBe(sender);

  const decided = await call(page, token, "mail.decide_group", {
    id: posted.id,
    approve: true,
    note: "Go ahead",
  });
  expect(decided.state).toBe("approved");

  const listed = await call(page, token, "mail.list", { limit: 50 });
  const rows = (listed.rows as Array<Record<string, unknown>>).filter(
    (row) => row.about === posted.id,
  );
  expect(rows.filter((row) => row.kind === "mail_group")).toHaveLength(2);
  const notice = rows.find((row) => row.kind === "mail_group_notice");
  expect(notice?.address).toBe(sender);
  expect(String(notice?.body ?? "")).toContain("Go ahead");
});
