import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// What the assistant keeps (spec 095), walked at a phone's width and a
// laptop's and photographed: something remembered and forgotten, a
// conversation listed, opened and deleted, the owner's instructions written,
// and a box that offers a draft filled by the walks' model and left unsaved.
// That nobody else reads a conversation, the earlier words sent again, the
// version a turn ran under, erasure and the nightly sweep are
// `platform/tests/agent_memory.rs`. The walks share one workspace and run
// side by side, so this one never takes the model away: the button's answer
// with no model is the platform's test.

test.describe.configure({ mode: "serial" });

async function caller(page: Page, token: string) {
  return async (action: string, context: Record<string, unknown>) => {
    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
    return response.json();
  };
}

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** The walks' model, registered unless another walk did it first. */
async function aModel(page: Page, token: string): Promise<void> {
  const call = await caller(page, token);
  const shown = await call("agents.model", {});
  if (shown.model) return;
  await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: {
      surfaceId: "",
      action: "agents.set_model",
      context: { place: "local", endpoint: "walk-model", model: "walk-model" },
    },
  });
  expect((await call("agents.model", {})).model).toBeTruthy();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the assistant remembers, keeps a conversation and drafts (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const stamp = unique();
    // A long run of digits is a reference, and one in the workspace's
    // instructions is refused before it is sent (spec 148). Letters stay
    // as the person wrote them.
    const mark = stamp.replace(/[0-9]/g, (digit) => "abcdefghij".charAt(Number(digit)));
    await aModel(page, token);
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // Something to remember, and forgotten again.
    await menu(page, text("agents.nav.memory"));
    await expect(page.getByRole("heading", { level: 1, name: text("agents.title.memory"), exact: true })).toBeVisible();
    const remembered = `Answer briefly ${stamp}`;
    await page.getByLabel(text("agents.field.remember"), { exact: true }).fill(remembered);
    await page.getByRole("button", { name: text("agents.action.remember"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: remembered })).toBeVisible();
    await fits();
    await page
      .getByRole("combobox", { name: text("agents.field.item"), exact: true })
      .selectOption({ label: remembered });
    await page.getByRole("button", { name: text("agents.action.forget_item"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: remembered })).toHaveCount(0);

    // A conversation, asked through the door as the screen asks, listed,
    // opened and deleted.
    // Under a set already lent where there is one: lending a set again
    // replaces its lending, and another walk may be using it.
    const lent = await call("agents.lent", {});
    const rows = (lent.rows ?? lent) as { rights: string }[];
    let rights = rows[0]?.rights;
    if (!rights) {
      rights = "sales.drafting_quotes";
      await call("agents.lend", { rights });
    }
    const asked = `Hello ${stamp}`;
    const answered = await call("agents.ask", { words: asked, rights });
    expect(answered.conversation).toBeTruthy();
    await menu(page, text("agents.nav.conversations"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("agents.title.conversations"), exact: true }),
    ).toBeVisible();
    await page.getByRole("row").filter({ hasText: asked }).click();
    await expect(page.getByRole("heading", { level: 1, name: asked })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: "I did not understand." })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`conversation-${name}.png`), fullPage: true });
    await page.getByRole("button", { name: text("agents.action.forget_conversation"), exact: true }).click();
    await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(
      page.getByRole("heading", { level: 1, name: text("agents.title.conversations"), exact: true }),
    ).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: asked })).toHaveCount(0);

    // The owner's instructions, a version kept.
    await menu(page, text("agents.nav.instructions"));
    const instructions = `We repair pumps ${mark}. Be brief.`;
    await page.getByLabel(text("agents.field.instructions"), { exact: true }).fill(instructions);
    await page.getByRole("button", { name: text("agents.action.set_instructions"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: instructions })).toBeVisible();
    await fits();

    // A box that offers a draft: empty, it asks for words; with words, it is
    // filled, and nothing is saved until the form is.
    await menu(page, text("repair.nav.orders"));
    await page.getByRole("button", { name: text("repair.action.open"), exact: true }).click();
    const opening = page.getByRole("dialog");
    const box = opening.getByLabel(text("repair.field.description"), { exact: true });
    const draft = opening.getByRole("button", { name: text("agents.action.draft"), exact: true });
    await draft.click();
    await expect(opening.getByText(text("agents.draft_needs_words"), { exact: true })).toBeVisible();
    await box.fill(`a leaking seal ${mark}`);
    await draft.click();
    await expect(box).toHaveValue(`A first version: a leaking seal ${mark}`);
    await expect(opening.getByText(text("agents.drafted"), { exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`draft-${name}.png`), fullPage: true });
    const orders = await call("repair.orders", {});
    expect(JSON.stringify(orders)).not.toContain(mark);
  });
}
