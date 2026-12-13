import { expect, test, type Page } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// The online mark (spec 178). Signing in beats, a team channel lists its
// creator, and that person's face says they are online.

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

test("the online indicator shows on a channel member", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const name = `Here ${unique()}`;

  await call(page, token, "presence.beat", {});
  const made = await call(page, token, "talk.create_channel", { name, kind: "team" });
  const channel = made.channel;
  expect(channel !== null && typeof channel === "object").toBeTruthy();

  // The face reads the client's own list. Wait until that list has been
  // fetched, then open the channel so the mark is online on first draw.
  const listed = page.waitForResponse(
    (response) =>
      response.request().method() === "POST" &&
      (response.request().postData() ?? "").includes("presence.who") &&
      response.ok(),
  );
  await page.reload();
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible();
  await listed;

  await page.getByRole("button", { name: text("helper.open"), exact: true }).click();
  const bubble = page.getByRole("dialog", { name: text("helper.title") });
  await bubble.getByRole("button", { name: text("helper.tab.messages"), exact: true }).click();
  await bubble.getByRole("button", { name, exact: true }).click();

  await expect(bubble.locator(`[aria-label="${text("presence.online")}"]`)).toBeVisible();
});
