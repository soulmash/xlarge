import { expect, test } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// Writing to the team (spec 036). A person writes from the bubble; the walk
// is Yerly Tech's support console, reading at the company door with its key, from its
// address and as one of its accounts, and answering there. The answer rings
// the person's bell, and the bell opens the bubble on the conversation. The
// console reads the writer by name and role, never by address. Walked at a
// phone's width and a laptop's, and photographed.

// The port `playwright.config.ts` gave the door. Read without Node's types,
// which this client does not carry.
const environment = (globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env;
const companyPort = environment?.XLARGE_E2E_COMPANY_PORT ?? "3191";
const door = `http://127.0.0.1:${companyPort}`;
/** The key whose digest `fixtures/console-key.sha256` keeps. */
const KEY = "a-console-key-for-the-walks-only-0f3e9c1d7b2a";
/** One of the console's accounts: a ULID. */
const ACCOUNT = "01M49S2PS95KNXM04Y0S5J8QFB";

type Conversation = { id: string; name: string; role: string; messages: { side: string; text: string }[] };

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a person writes to the team and reads its answer (${name})`, async ({ page, request }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const words = `The quote will not print ${unique()}`;

    await page.getByRole("button", { name: text("helper.open"), exact: true }).click();
    const bubble = page.getByRole("dialog", { name: text("helper.title") });
    await bubble.getByRole("button", { name: text("helper.write_to_team") }).click();
    await bubble.getByRole("textbox", { name: text("helper.message") }).fill(words);
    await bubble.getByRole("button", { name: text("helper.send"), exact: true }).click();
    await expect(bubble.getByText(words)).toBeVisible();
    await expect(bubble.getByText(text("helper.waiting"))).toBeVisible();

    // The console reads it at the company door.
    const asked = {
      authorization: `Bearer ${KEY}`,
      "x-console-account": ACCOUNT,
    };
    const read = await request.get(`${door}/company/v1/support?state=open`, { headers: asked });
    expect(read.ok(), await read.text()).toBeTruthy();
    const body = await read.text();
    expect(body).not.toContain("dev@localhost");
    const conversation = (JSON.parse(body) as Conversation[]).find(
      (row) => row.messages[0]?.text === words,
    );
    expect(conversation, body).toBeTruthy();
    expect(conversation!.role).toBe("owner");

    // Turned away without the key.
    const stranger = await request.get(`${door}/company/v1/support`, {
      headers: { "x-console-account": ACCOUNT },
    });
    expect(stranger.status()).toBe(403);

    // And answers there, once however often it is sent.
    const answer = `Choose a printer in the page settings ${unique()}`;
    for (let n = 0; n < 2; n += 1) {
      const replied = await request.post(`${door}/company/v1/support/${conversation!.id}/reply`, {
        headers: { ...asked, "idempotency-key": `walk-${conversation!.id}` },
        data: { text: answer },
      });
      expect(replied.ok(), await replied.text()).toBeTruthy();
    }

    // The bell rings, and opens the bubble on the conversation.
    await page.keyboard.press("Escape");
    const bell = page.getByRole("button", { name: text("shell.notifications") });
    await bell.click();
    await page.getByRole("button", { name: text("support.replied") }).first().click();
    await expect(bubble).toBeVisible();
    // Listed by its newest words: the team's.
    await bubble.getByRole("button", { name: new RegExp(answer) }).click();
    await expect(bubble.getByText(words)).toBeVisible();
    await expect(bubble.getByText(answer)).toHaveCount(1);
    await expect(bubble.getByText(text("helper.answered"))).toBeVisible();
    // Where the person was is where they still are.
    await expect(page.getByRole("heading", { name: text("notify.title.page") })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`messages-${name}.png`) });
  });
}
