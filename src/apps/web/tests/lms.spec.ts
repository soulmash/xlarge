import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// Courses, assignment, my training and competence (spec 168), walked at a
// phone's width and a laptop's. Publishing and the five questions go through
// the action API; the screens are what a person opens.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a published course, an assignment and competence evidence (${name})`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const call = async (action: string, context: Record<string, unknown>) => {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
      return response.json();
    };

    const person = `Lms ${stamp}`;
    const card = await call("employees.create", { name: person, hiredAt: "2020-01-01" });
    const drafted = await call("trainings.course_draft", {
      code: `l${stamp}`,
      title: `Fire ${stamp}`,
    });
    const course = drafted.rows.find((row: { title: string }) => row.title === `Fire ${stamp}`);
    expect(course, JSON.stringify(drafted)).toBeTruthy();
    for (let n = 1; n <= 5; n += 1) {
      await call("trainings.question_save", {
        course: course.id,
        prompt: `Question ${n} ${stamp}`,
        choices: "Yes\nNo",
        correct: 0,
      });
    }
    const editor = await call("trainings.course_editor", {});
    const ready = editor.rows.find((row: { id: string }) => row.id === course.id);
    expect(ready, JSON.stringify(editor)).toBeTruthy();
    await call("trainings.course_publish", { id: ready.id, version: ready.version });

    await menu(page, text("trainings.nav.course_editor"));
    await expect(page.getByRole("cell", { name: ready.code, exact: true })).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`editor-${name}.png`), fullPage: true });

    await menu(page, text("trainings.nav.course"));
    // The questions list repeats the course code, so the course row is the first cell.
    await expect(page.getByRole("cell", { name: ready.code, exact: true }).first()).toBeVisible();
    await fits();

    await menu(page, text("trainings.nav.course_results"));
    await page.getByRole("button", { name: text("trainings.action.assign"), exact: true }).click();
    const assigning = page.getByRole("dialog");
    await assigning
      .getByRole("combobox", { name: text("trainings.field.course"), exact: true })
      .selectOption({ label: ready.code });
    const target = `person:${card.id}`;
    await assigning.getByLabel(text("trainings.field.target"), { exact: true }).fill(target);
    await assigning.getByLabel(text("trainings.field.due_on"), { exact: true }).fill("2026-12-01");
    await assigning.getByRole("button", { name: text("trainings.action.assign"), exact: true }).click();
    // The enrolment row carries the same code. The assignment row is the one that names the person.
    const assigned = page.getByRole("row").filter({ hasText: ready.code }).filter({ hasText: target });
    await expect(assigned).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`results-${name}.png`), fullPage: true });
    await assigned.getByRole("cell", { name: ready.code, exact: true }).click();
    await expect(
      page.getByRole("heading", { level: 1, name: text("trainings.title.assignment_history"), exact: true }),
    ).toBeVisible();
    await fits();

    await menu(page, text("trainings.nav.my_training"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("trainings.title.my_training"), exact: true }),
    ).toBeVisible();
    await fits();

    await menu(page, text("trainings.nav.competence"));
    await page.getByRole("button", { name: text("trainings.action.add_competence"), exact: true }).click();
    const recording = page.getByRole("dialog");
    await recording
      .getByRole("combobox", { name: text("trainings.field.employee"), exact: true })
      .selectOption({ label: person });
    const evidence = `Walk ${stamp}`;
    await recording.getByLabel(text("trainings.field.title"), { exact: true }).fill(evidence);
    await recording.getByLabel(text("trainings.field.assessed_on"), { exact: true }).fill("2026-01-15");
    await recording.getByRole("button", { name: text("trainings.action.add_competence"), exact: true }).click();
    const recorded = page.getByRole("row").filter({ hasText: evidence });
    await expect(recorded).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`competence-${name}.png`), fullPage: true });
    await recorded.getByRole("cell", { name: evidence, exact: true }).click();
    await expect(
      page.getByRole("heading", { level: 1, name: text("trainings.title.competence_history"), exact: true }),
    ).toBeVisible();
    await fits();
  });
}
