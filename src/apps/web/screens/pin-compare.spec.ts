import { expect, test, type Page } from "@playwright/test";
import { doorOffers, frontDoor, labels, openEntry, signIn } from "../tests/session";

// Pictures for the Solid pin move: the front page, a list, and a form, at a
// desk width and a phone width. Not a test of behaviour. `just screenshots`
// does not run this; it is invoked by name and the pictures are compared by
// eye, then the file goes.

type Row = { id: string; [key: string]: unknown };

async function shoot(page: Page, name: string): Promise<void> {
  const out = String(test.info().config.metadata.shots ?? "../../../target/screenshots/now");
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${out}/${name}.png` });
}

test("front page, list and form at 1440 and 390", async ({ page }) => {
  const offers = await doorOffers(page);
  await page.route("**/api/v1/demo", (route) => route.fulfill({ json: frontDoor(offers) }));
  const text = await labels(page);

  for (const [width, height, name] of [
    [1440, 900, "front-1440"],
    [390, 844, "front-390"],
  ] as const) {
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible();
    await shoot(page, name);
  }

  await page.unroute("**/api/v1/demo");
  await page.setViewportSize({ width: 1440, height: 900 });
  const token = await signIn(page);
  const act = async (action: string, context: Record<string, unknown>): Promise<Row> => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return (await answer.json()) as Row;
  };
  // turkish-on-purpose: the name a person at the counter writes on the form.
  const what = "Köy Çeşmesi Kooperatifi";
  await act("partners.create", { name: what, kind: "customer" });

  await openEntry(page, text("partners.nav.partners"));
  await expect(page.getByRole("cell", { name: what })).toBeVisible();
  await shoot(page, "list-1440");

  await page.getByRole("button", { name: text("partners.action.create") }).click();
  await expect(page.getByRole("heading", { name: text("partners.title.new") })).toBeVisible();
  await expect(page.getByLabel(text("partners.field.name"))).toBeVisible();
  await shoot(page, "form-1440");

  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible();
  await page.getByRole("button", { name: text("shell.menu") }).click();
  await openEntry(page, text("partners.nav.partners"));
  await expect(page.getByRole("cell", { name: what })).toBeVisible();
  await shoot(page, "list-390");

  await page.getByRole("button", { name: text("partners.action.create") }).click();
  await expect(page.getByRole("heading", { name: text("partners.title.new") })).toBeVisible();
  await expect(page.getByLabel(text("partners.field.name"))).toBeVisible();
  await shoot(page, "form-390");
});
