import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_PASSWORD, labels, revealEntry, signIn, unique } from "./session";

// Objectives, satisfaction and the annual report (spec 102), at a phone's
// width and a laptop's. The phone walk writes an objective, a survey answer
// and the year's signed report. The desktop walk reads what the phone left.
// It came from the commercial tier's `walk-qms-102.spec.ts` when qms joined
// the core (spec 207 step 3.C); nothing in it is a vertical's, so the
// community suite starts it.

test.describe.configure({ mode: "serial" });

// The phone walk writes these. The desktop walk reads the same rows.
let objective = "";
let survey = "";

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function fits(page: Page): Promise<void> {
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
}

async function act(page: Page, token: string, action: string, context: Record<string, unknown>): Promise<void> {
  const answer = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
}

async function sent(page: Page, action: string, press: () => Promise<void>): Promise<void> {
  const waiting = page.waitForResponse(
    (response) =>
      response.url().includes("/api/v1/action") &&
      response.request().method() === "POST" &&
      (response.request().postData() ?? "").includes(action),
  );
  await press();
  const made = await waiting;
  expect(made.ok(), await made.text()).toBeTruthy();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the objective, satisfaction and annual report screens fit (${name})`, async ({ page }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);

    if (name === "phone") {
      const stamp = unique();
      objective = `On-time deliveries ${stamp}`;
      survey = `October survey ${stamp}`;
      await act(page, token, "esign.generate_key", {});
      await act(page, token, "esign.grant", {
        documentKind: "review",
        meaning: "approved",
        role: "owner",
      });

      await menu(page, text("qms.nav.objectives"));
      await expect(page.getByRole("heading", { name: text("qms.title.objectives") })).toBeVisible();
      await fits(page);
      await page.getByRole("button", { name: text("qms.action.add_objective"), exact: true }).click();
      const adding = page.getByRole("dialog");
      await adding.getByLabel(text("qms.field.title")).fill(objective);
      await adding.getByLabel(text("qms.field.target")).fill("95 percent");
      await adding.getByLabel(text("qms.field.measure")).fill("Deliveries on time");
      await sent(page, "qms.add_objective", () =>
        adding.getByRole("button", { name: text("qms.action.add_objective"), exact: true }).click(),
      );
      await expect(page.getByRole("dialog")).toBeHidden();
      await expect(page.getByRole("heading", { name: objective })).toBeVisible();
      await expect(page.getByRole("definition").getByText(text("qms.state.active"), { exact: true })).toBeVisible();
      await fits(page);

      await page.getByRole("button", { name: text("qms.action.record_result"), exact: true }).click();
      const recording = page.getByRole("dialog");
      await recording.getByLabel(text("qms.field.period")).fill("2026-10");
      await recording.getByLabel(text("qms.field.value")).fill("12");
      await sent(page, "qms.record_result", () =>
        recording.getByRole("button", { name: text("qms.action.record_result"), exact: true }).click(),
      );
      await expect(page.getByRole("dialog")).toBeHidden();
      await expect(page.getByRole("row").filter({ hasText: "2026-10" }).filter({ hasText: "12" })).toBeVisible();

      await menu(page, text("qms.nav.surveys"));
      await expect(page.getByRole("heading", { name: text("qms.title.surveys") })).toBeVisible();
      await fits(page);
      await page.getByRole("button", { name: text("qms.action.add_survey"), exact: true }).click();
      const asking = page.getByRole("dialog");
      await asking.getByLabel(text("qms.field.title")).fill(survey);
      await asking.getByLabel(text("qms.field.asked_on")).fill("2026-10-22");
      await sent(page, "qms.add_survey", () =>
        asking.getByRole("button", { name: text("qms.action.add_survey"), exact: true }).click(),
      );
      await expect(page.getByRole("dialog")).toBeHidden();
      await expect(page.getByRole("heading", { name: survey })).toBeVisible();
      await fits(page);

      await page.getByRole("button", { name: text("qms.action.answer_survey"), exact: true }).click();
      const answering = page.getByRole("dialog");
      await answering.getByLabel(text("qms.field.score")).fill("4");
      await sent(page, "qms.answer_survey", () =>
        answering.getByRole("button", { name: text("qms.action.answer_survey"), exact: true }).click(),
      );
      await expect(page.getByRole("dialog")).toBeHidden();
      await expect(page.getByRole("row").filter({ hasText: "4" })).toBeVisible();

      await menu(page, text("qms.nav.satisfaction"));
      await expect(page.getByRole("heading", { name: text("qms.title.satisfaction") })).toBeVisible();
      await expect(page.getByRole("row").filter({ hasText: "2026-10" }).filter({ hasText: "4.0" })).toBeVisible();
      await fits(page);

      await menu(page, text("qms.nav.annual"));
      await expect(page.getByRole("heading", { name: text("qms.title.annual_reports") })).toBeVisible();
      await fits(page);
      await page.getByRole("button", { name: text("qms.action.make_report"), exact: true }).click();
      const making = page.getByRole("dialog");
      await making.getByLabel(text("qms.field.year")).fill("2026");
      await making.getByLabel(text("qms.field.password")).fill(DEVELOPER_PASSWORD);
      await sent(page, "qms.make_annual_report", () =>
        making.getByRole("button", { name: text("qms.action.make_report"), exact: true }).click(),
      );
      await expect(page.getByRole("dialog")).toBeHidden();
      await expect(page.getByRole("heading", { name: "2026", exact: true })).toBeVisible();
      await expect(page.getByRole("row").filter({ hasText: objective })).toBeVisible();
      await expect(page.getByRole("row").filter({ hasText: "2026-10" }).filter({ hasText: "4.0" })).toBeVisible();
      await fits(page);
      return;
    }

    await menu(page, text("qms.nav.objectives"));
    await expect(page.getByRole("heading", { name: text("qms.title.objectives") })).toBeVisible();
    await page.getByRole("row").filter({ hasText: objective }).click();
    await expect(page.getByRole("heading", { name: objective })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: "2026-10" }).filter({ hasText: "12" })).toBeVisible();
    await fits(page);

    await menu(page, text("qms.nav.surveys"));
    await page.getByRole("row").filter({ hasText: survey }).click();
    await expect(page.getByRole("heading", { name: survey })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: "4" })).toBeVisible();
    await fits(page);

    await menu(page, text("qms.nav.satisfaction"));
    await expect(page.getByRole("heading", { name: text("qms.title.satisfaction") })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: "2026-10" }).filter({ hasText: "4.0" })).toBeVisible();
    await fits(page);

    await menu(page, text("qms.nav.annual"));
    await expect(page.getByRole("heading", { name: text("qms.title.annual_reports") })).toBeVisible();
    await page.getByRole("row").filter({ hasText: "2026" }).click();
    await expect(page.getByRole("heading", { name: "2026", exact: true })).toBeVisible();
    await expect(page.getByRole("row").filter({ hasText: objective })).toBeVisible();
    await fits(page);
  });
}
