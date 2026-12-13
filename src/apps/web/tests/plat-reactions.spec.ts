import { expect, test, type Page } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// A reaction on a channel message (spec 178, one per person per emoji in spec 195).
// The channel panel shows the message, and each emoji stays beside the others.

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

function reaction(text: (code: string) => string, emoji: string, count: number): string {
  return text("talk.react").replace("{emoji}", emoji).replace("{count}", String(count));
}

// The channel shows the message, and one emoji: a click adds it, the same click clears it.
test("a channel message can take a reaction", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const name = `React ${stamp}`;
  const said = `Hello ${stamp}`;

  const made = await call(page, token, "talk.create_channel", { name, kind: "team" });
  const channel = made.channel as { id?: string };
  await call(page, token, "talk.channel_write", { id: channel.id, text: said });

  await page.getByRole("button", { name: text("helper.open"), exact: true }).click();
  const bubble = page.getByRole("dialog", { name: text("helper.title") });
  await bubble.getByRole("button", { name: text("helper.tab.messages"), exact: true }).click();
  await bubble.getByRole("button", { name, exact: true }).click();

  await expect(bubble.getByText(said)).toBeVisible();
  await expect(bubble.getByRole("button", { name: text("talk.channel.members") })).toHaveCount(0);

  const thumb = bubble.getByRole("button", { name: reaction(text, "👍", 0), exact: true });
  await thumb.click();
  const once = bubble.getByRole("button", { name: reaction(text, "👍", 1), exact: true });
  await expect(once).toBeVisible();
  // A second emoji stays. Clearing the first leaves the second.
  await bubble.getByRole("button", { name: reaction(text, "✅", 0), exact: true }).click();
  await expect(bubble.getByRole("button", { name: reaction(text, "👍", 1), exact: true })).toBeVisible();
  await expect(bubble.getByRole("button", { name: reaction(text, "✅", 1), exact: true })).toBeVisible();
  await bubble.getByRole("button", { name: reaction(text, "👍", 1), exact: true }).click();
  await expect(bubble.getByRole("button", { name: reaction(text, "👍", 0), exact: true })).toBeVisible();
  await expect(bubble.getByRole("button", { name: reaction(text, "✅", 1), exact: true })).toBeVisible();

  // The panel posts too: what a person types appears, newest at the bottom.
  const answer = `Posted from the panel ${unique()}`;
  await bubble.getByLabel(text("talk.write_here")).fill(answer);
  await bubble.getByRole("button", { name: text("talk.send"), exact: true }).click();
  await expect(bubble.getByText(answer)).toBeVisible();
  await expect(bubble.getByLabel(text("talk.write_here"))).toHaveValue("");

  // Paged with the existing cursor: fifty to a page, newest at the bottom,
  // and "more" brings the older ones in above them.
  for (let at = 0; at < 51; at += 1) {
    await call(page, token, "talk.channel_write", { id: channel.id, text: `Seq ${stamp} ${at}` });
  }
  await bubble.getByRole("button", { name: text("helper.back"), exact: true }).click();
  await bubble.getByRole("button", { name, exact: true }).click();
  await expect(bubble.getByText(`Seq ${stamp} 0`, { exact: true })).toHaveCount(0);
  const newer = bubble.getByText(`Seq ${stamp} 50`, { exact: true });
  const older = bubble.getByText(`Seq ${stamp} 1`, { exact: true });
  await expect(newer).toBeVisible();
  await expect(older).toBeVisible();
  const newerBox = await newer.boundingBox();
  const olderBox = await older.boundingBox();
  expect(newerBox !== null && olderBox !== null && newerBox.y > olderBox.y).toBe(true);
  await bubble.getByRole("button", { name: text("list.more"), exact: true }).click();
  await expect(bubble.getByText(`Seq ${stamp} 0`, { exact: true })).toBeVisible();
});
