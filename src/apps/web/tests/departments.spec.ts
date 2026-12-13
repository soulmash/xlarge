import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique, valueBeside } from "./session";

// A department's screen (spec 009): added from the list, its name corrected
// by clicking it, its people listed and its head named from them — both hung
// in it by `employees` — and the head's own card saying which department they
// head.
//
// The expected text is never written here: every label comes from the
// dictionary the server sends.

test("a department is added, corrected in place, and names its head from its people", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const act = async (action: string, context: Record<string, unknown>) => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return answer.json();
  };
  const stamp = unique();
  const code = `D${stamp}`;
  const name = `Quality ${stamp}`;
  const ayla = `Ayla ${stamp}`;
  const burak = `Burak ${stamp}`;

  // Added from its form, which the list now offers.
  await openEntry(page, text("departments.nav.departments"));
  await expect(page.getByRole("heading", { name: text("departments.title.list") })).toBeVisible();
  await page.getByRole("button", { name: text("departments.action.create") }).click();
  await page.getByLabel(text("departments.field.code")).fill(code);
  await page.getByLabel(text("departments.field.name")).fill(name);
  await page.getByRole("button", { name: text("action.save") }).click();
  await expect(page.getByRole("heading", { name: text("departments.title.list") })).toBeVisible();

  // Two people in it.
  await act("employees.create", { name: ayla, department: code });
  await act("employees.create", { name: burak, department: code });

  await page.getByPlaceholder(text("list.search")).fill(name);
  await page.getByRole("cell", { name, exact: true }).click();
  await expect(page.getByRole("heading", { name })).toBeVisible();
  await expect(page.getByRole("heading").getByText(text("departments.archived.false"))).toBeVisible();
  await expect(page.getByRole("cell", { name: ayla, exact: true })).toBeVisible();
  await expect(page.getByRole("cell", { name: burak, exact: true })).toBeVisible();
  await expect(valueBeside(page, text("employees.field.head"))).toHaveText("—");

  // Its name, corrected by clicking it.
  const renamed = `${name} Control`;
  await page.getByTitle(text("detail.correct").replace("{field}", text("departments.field.name")), { exact: true }).click();
  const box = page.getByLabel(text("departments.field.name"), { exact: true });
  await box.fill(renamed);
  await box.press("Enter");
  await expect(page.getByRole("heading", { name: renamed })).toBeVisible();

  // Its head, named from the people on the staff.
  await page.getByRole("button", { name: text("employees.action.name_head"), exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("combobox", { name: text("employees.field.head"), exact: true }).selectOption({ label: ayla });
  await dialog.getByRole("button", { name: text("employees.action.name_head"), exact: true }).click();
  await expect(valueBeside(page, text("employees.field.head"))).toHaveText(ayla);

  // The head's own card says which department they head.
  await page.getByRole("cell", { name: ayla, exact: true }).click();
  await expect(page.getByRole("heading", { name: ayla })).toBeVisible();
  await expect(valueBeside(page, text("employees.field.heads"))).toHaveText(renamed);
  await expect(valueBeside(page, text("employees.field.department"))).toHaveText(renamed);
});
