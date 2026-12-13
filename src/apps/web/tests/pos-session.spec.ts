import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// A cashier opens a till session with the cash counted in (spec 178, A46).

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
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

test("a cashier opens a session with the cash counted in", async ({ page }) => {
  test.setTimeout(120_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const till = `Till ${unique()}`;
  await call("pos.add_till", { name: till, shelf: "STOCK", discountLimit: "100" });

  await menu(page, text("pos.nav.sales"));
  await page.getByRole("button", { name: text("pos.action.open_session"), exact: true }).click();
  const opening = page.getByRole("dialog");
  await opening.getByRole("combobox", { name: text("pos.field.till") }).selectOption({ label: till });
  await opening.getByLabel(text("pos.field.opening_cash"), { exact: true }).fill("100");
  await opening.getByRole("button", { name: text("pos.action.open_session"), exact: true }).click();

  await expect(page.getByRole("heading", { level: 1, name: new RegExp(till) })).toBeVisible();
  await expect(page.getByRole("heading").getByText(text("pos.state.open"))).toBeVisible();
  await expect(page.locator("dt", { hasText: text("pos.field.opening_cash") }).locator("xpath=following-sibling::dd[1]")).toContainText("100");
});
