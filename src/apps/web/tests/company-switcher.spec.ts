import { expect, test } from "@playwright/test";
import { labels, showFullMenu, signIn, unique } from "./session";

// The company switcher (spec 189). One company hides it, on a phone and on a
// desktop. Two companies show it in the header, and choosing one is the
// session's current company. The id sorts after "the", so a session that has
// not switched stays on the first company. The runner launches Chromium; this
// file does not. It runs last: a second company ends the rule that a person
// with no membership still sees the only company.

test("the header switches company on a phone and a desktop", async ({ page }) => {
  const text = await labels(page);
  const company = page.getByRole("combobox", { name: text("shell.company"), exact: true });

  await page.setViewportSize({ width: 390, height: 844 });
  const token = await signIn(page);
  await expect(company).toHaveCount(0);
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(company).toHaveCount(0);

  const stamp = unique();
  const id = `z${stamp}`;
  const called = `North ${stamp}`;
  const added = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: {
      surfaceId: "",
      action: "identity.add_company",
      context: { id, name: called },
    },
  });
  const refused = added.ok() ? "" : await added.text();
  expect(added.ok(), refused).toBeTruthy();

  const choose = async (value: string) => {
    if ((await company.inputValue()) === value) return;
    const saved = page.waitForResponse(
      (response) =>
        response.request().method() === "POST" &&
        (response.request().postData() ?? "").includes("shell.set_company") &&
        response.ok(),
    );
    await company.selectOption({ value });
    await saved;
    await expect(company).toHaveValue(value);
  };

  for (const [width, height] of [
    [390, 844],
    [1280, 800],
  ] as const) {
    await page.setViewportSize({ width, height });
    await page.reload();
    await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
      timeout: 15_000,
    });
    await showFullMenu(page, text);
    await expect(company).toBeVisible();
    await expect(company.locator("option", { hasText: called })).toHaveCount(1);
    // The desktop reloads the session the phone already switched, so it
    // chooses the first company and then this one. Both choices are posts.
    if (width > 400 && (await company.inputValue()) === id) {
      await choose("the");
    }
    await choose(id);
  }

  const described = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action: "shell.describe", context: {} },
  });
  const denied = described.ok() ? "" : await described.text();
  expect(described.ok(), denied).toBeTruthy();
  const body = (await described.json()) as { currentCompany?: string };
  expect(body.currentCompany).toBe(id);
});
