import { expect, test, type Locator, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// The partner's automatic-posting flag (spec 196). Off until somebody ticks it.

function formOf(screen: Locator, buttonName: string): Locator {
  return screen.getByRole("button", { name: buttonName, exact: true }).locator("xpath=ancestor::form[1]");
}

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

test("a partner opts in to posting future drafts on their day", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const name = `Autopost ${unique()}`;
  await call("partners.create", { name, kind: "customer" });

  await openEntry(page, text("partners.nav.partners"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { level: 1, name: text("partners.title.list"), exact: true }),
  ).toBeVisible();
  await screen.getByPlaceholder(text("list.search"), { exact: true }).fill(name);
  await screen.getByRole("cell", { name, exact: true }).click();
  await expect(
    screen.getByRole("heading", {
      level: 1,
      name: `${name} ${text("partners.archived.false")}`,
      exact: true,
    }),
  ).toBeVisible();

  const form = formOf(screen, text("partners.action.set_auto_post"));
  await form.getByLabel(text("partners.field.auto_post"), { exact: true }).check();
  await form.getByRole("button", { name: text("partners.action.set_auto_post"), exact: true }).click();
  await expect(form.getByLabel(text("partners.field.auto_post"), { exact: true })).toBeChecked();
});
