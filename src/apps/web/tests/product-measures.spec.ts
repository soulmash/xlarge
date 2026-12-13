import { expect, test, type Locator, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Weight and volume a tax formula reads (spec 196). Zero until somebody sets them.

function formOf(screen: Locator, buttonName: string): Locator {
  return screen
    .getByRole("button", { name: buttonName, exact: true })
    .locator("xpath=ancestor::form[1]");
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

test("a product stores the weight and volume a tax formula reads", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const sku = `W${unique()}`;
  const name = `Olcu ${sku}`;
  const made = (await call("products.create", {
    sku,
    name,
    unit: "KG",
  })) as { id: string };
  expect(made.id).toBeTruthy();

  await openEntry(page, text("products.nav.products"));
  const screen = page.getByRole("main");
  await expect(
    screen.getByRole("heading", { level: 1, name: text("products.title.list"), exact: true }),
  ).toBeVisible();
  await screen.getByPlaceholder(text("list.search"), { exact: true }).fill(sku);
  await screen.getByRole("cell", { name: sku, exact: true }).click();
  await expect(
    screen.getByRole("heading", {
      level: 1,
      name: `${name} ${text("products.archived.false")}`,
      exact: true,
    }),
  ).toBeVisible();

  const form = formOf(screen, text("products.action.set_measures"));
  await form.getByLabel(text("products.field.weight"), { exact: true }).fill("2.5");
  await form.getByLabel(text("products.field.volume"), { exact: true }).fill("0.4");
  const saved = page.waitForResponse(
    (response) =>
      response.request().method() === "POST" &&
      (response.request().postData() ?? "").includes("products.update"),
  );
  await form
    .getByRole("button", { name: text("products.action.set_measures"), exact: true })
    .click();
  const response = await saved;
  expect(response.ok(), await response.text()).toBeTruthy();
  const body = (await response.json()) as { weight: string | number; volume: string | number };
  expect(String(body.weight)).toBe("2.5");
  expect(String(body.volume)).toBe("0.4");
});
