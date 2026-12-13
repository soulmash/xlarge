import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, press, revealEntry, signIn, unique } from "./session";

// Work orders (spec 110), walked at a phone's width and a laptop's and
// photographed: a job written and given to the person signed in, begun,
// asked to be closed, refused their own approval, sent back; an overdue one
// banded on the list and found in the palette by its number. Two people,
// the bell, a manager's own close approved by another, the rehearsal of
// eight at once and the links to quality are `work_orders/tests/rules.rs`
// and `just rehearse jobs`.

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

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a job is written, worked and sent back, and a late one is found (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // Written on the list's own form, given to the person signed in.
    await menu(page, text("work_orders.nav.work_orders"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("work_orders.title.list"), exact: true }),
    ).toBeVisible();
    await press(page.getByRole("button", { name: text("work_orders.action.create"), exact: true }));
    const writing = page.getByRole("dialog");
    const title = `Inspect the hoods ${stamp}`;
    await writing.getByLabel(text("work_orders.field.title"), { exact: true }).fill(title);
    await writing
      .getByRole("combobox", { name: text("work_orders.field.kind"), exact: true })
      .selectOption({ label: text("work_orders.kind.inspection") });
    await writing
      .getByRole("combobox", { name: text("work_orders.field.person"), exact: true })
      .selectOption({ label: DEVELOPER_EMAIL });
    await writing.getByRole("button", { name: text("work_orders.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: /^IS-\d{4}-\d{4,}/ })).toBeVisible();
    await fits();

    // Begun, asked to be closed, and refused its own approval.
    await press(page.getByRole("button", { name: text("work_orders.action.start"), exact: true }));
    await expect(page.getByRole("heading").getByText(text("work_orders.state.in_progress"))).toBeVisible();
    await press(page.getByRole("button", { name: text("work_orders.action.ask_close"), exact: true }));
    const asking = page.getByRole("dialog");
    await asking.getByLabel(text("work_orders.field.asked_note"), { exact: true }).fill("All six pass");
    await asking.getByRole("button", { name: text("work_orders.action.ask_close"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("work_orders.state.waiting"))).toBeVisible();
    await press(page.getByRole("button", { name: text("work_orders.action.approve"), exact: true }));
    const confirming = page.getByRole("alertdialog");
    if (await confirming.isVisible()) {
      await confirming.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    }
    await expect(page.getByText(text("work_orders.needs_another"), { exact: true })).toBeVisible();

    // Sent back, with the reason.
    await press(page.getByRole("button", { name: text("work_orders.action.send_back"), exact: true }));
    const back = page.getByRole("dialog");
    await back.getByLabel(text("work_orders.field.reason"), { exact: true }).fill("Hood 4 is unlabelled");
    await back.getByRole("button", { name: text("work_orders.action.send_back"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("work_orders.state.in_progress"))).toBeVisible();
    await expect(page.getByText("Hood 4 is unlabelled").first()).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`job-${name}.png`), fullPage: true });

    // A late one, banded on the list and found in the palette.
    const yesterday = new Date(Date.now() - 2 * 24 * 60 * 60 * 1000).toISOString().slice(0, 10);
    const late = await call("work_orders.create", {
      title: `Late ${stamp}`,
      kind: "general",
      dueOn: yesterday,
    });
    await menu(page, text("work_orders.nav.work_orders"));
    await page.getByRole("searchbox", { name: text("list.search") }).fill(late.code);
    const row = page.getByRole("row").filter({ hasText: late.code });
    await expect(row).toContainText(text("work_orders.state.overdue"));
    await fits();
    await page.screenshot({ path: test.info().outputPath(`list-${name}.png`), fullPage: true });
    await page.keyboard.press("ControlOrMeta+k");
    const palette = page.getByRole("dialog", { name: text("shell.palette") });
    await expect(palette).toBeVisible();
    await page.keyboard.type(late.code);
    await palette
      .getByRole("option", { name: new RegExp(late.code) })
      .filter({ hasText: text("work_orders.nav.work_orders") })
      .click();
    await expect(page.getByRole("heading", { level: 1, name: new RegExp(`^${late.code}`) })).toBeVisible();
  });
}
