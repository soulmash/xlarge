import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unique } from "./session";

// Projects and timesheets (spec 089), walked at a phone's width and a
// laptop's and photographed: a project opened from the list, a task added and
// opened from the board, hours logged on it, and the week of one's own hours.
// The day's 24 hours, billing and the bell are `project/tests/rules.rs`,
// `project_walks.rs` and `just rehearse timesheets`.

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
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a project's task is added, worked on and its hours logged (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const title = `Website ${unique()}`;
    const task = `Home page ${unique()}`;
    await call("project.create", { name: title });

    await menu(page, text("project.nav.projects"));
    await expect(page.getByRole("heading", { level: 1, name: text("project.title.projects"), exact: true })).toBeVisible();
    await page.getByRole("row").filter({ hasText: title }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();

    // A task on the board, given to nobody, then opened from it.
    await press(page.getByRole("button", { name: text("project.action.add_task"), exact: true }));
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("project.field.task"), { exact: true }).fill(task);
    await adding.getByLabel(text("project.field.planned_hours"), { exact: true }).fill("6");
    await adding.getByRole("button", { name: text("project.action.add_task"), exact: true }).click();
    // The tasks are a board the project's surface wrote, so it opens as cards;
    // this walk reads a row. The task board's own first Liste does it: a second
    // switches its tree, and the record's activities below are grouped too.
    const card = page.locator("article").filter({ hasText: task });
    await expect(card).toBeVisible();
    await page
      .locator(".xl-card")
      .filter({ has: card })
      .getByRole("button", { name: text("list.rows"), exact: true })
      .first()
      .click();
    await expect(page.getByRole("row").filter({ hasText: task })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`project-board-${name}.png`), fullPage: true });
    await page.getByRole("row").filter({ hasText: task }).click();

    // Its hours, logged on its own screen.
    await expect(page.getByRole("heading", { name: task })).toBeVisible();
    await press(page.getByRole("button", { name: text("project.action.log_hours"), exact: true }));
    const logging = page.getByRole("dialog");
    await logging.getByLabel(text("project.field.hours"), { exact: true }).fill("1.5");
    await logging.getByLabel(text("project.field.text"), { exact: true }).fill("Drew the header");
    await logging.getByRole("button", { name: text("project.action.log_hours"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: "Drew the header" })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`project-task-${name}.png`), fullPage: true });

    // The week of one's own hours.
    await menu(page, text("project.nav.timesheet"));
    await expect(page.getByRole("heading", { level: 1, name: text("project.title.timesheet"), exact: true })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: task }).first()).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`project-timesheet-${name}.png`), fullPage: true });
  });

  test(`a project card shows the latest status (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const title = `Bridge ${unique()}`;
    const update = `Span ${unique()}`;
    await call("project.create", { name: title });

    await menu(page, text("project.nav.projects"));
    const main = page.getByRole("main");
    await expect(
      main.getByRole("heading", { level: 1, name: text("project.title.projects"), exact: true }),
    ).toBeVisible();
    await main.getByRole("row").filter({ hasText: title }).click();
    // The card's title is the project's own name, with its state in the same
    // heading. The screen title "Project" is not what the page shows.
    await expect(
      main.getByRole("heading", {
        level: 1,
        name: `${title} ${text("project.state.active")}`,
        exact: true,
      }),
    ).toBeVisible();
    await press(main.getByRole("button", { name: text("project.action.add_status"), exact: true }));
    const dialog = page.getByRole("dialog");
    await dialog
      .getByRole("combobox", { name: text("project.field.update_status"), exact: true })
      .selectOption({ label: text("project.update_status.at_risk") });
    await dialog.getByLabel(text("project.field.update_title"), { exact: true }).fill(update);
    await dialog.getByLabel(text("project.field.update_day"), { exact: true }).fill("2026-11-17");
    await dialog.getByLabel(text("project.field.update_note"), { exact: true }).fill(`Note ${unique()}`);
    await dialog.getByRole("button", { name: text("project.action.add_status"), exact: true }).click();
    await expect(main.getByRole("definition").getByText(update, { exact: true })).toBeVisible();
    await expect(
      main.getByRole("definition").getByText(text("project.update_status.at_risk"), { exact: true }),
    ).toBeVisible();
  });
}
