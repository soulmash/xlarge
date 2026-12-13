import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique, valueBeside } from "./session";

// An opening's mail address, and a survey that belongs to the interview
// (spec 178). The opening shows its address. Moving an applicant onto the
// interview sends the survey; answering it puts the score and that stage on
// the card. Opening `#survey=` in the address is the web client's door.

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

/** A list whose rows have a state is drawn as a board first; the rows are
 *  the same, shown as cards. These walks read cells. */
async function listMode(page: Page, text: (code: string) => string): Promise<void> {
  const list = page.getByRole("button", { name: text("list.rows"), exact: true });
  if (await list.isVisible()) await list.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`an opening has its address, and the interview score is on the card (${name})`, async ({ page }) => {
    test.setTimeout(150_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const stamp = unique();
    const title = `Technician ${stamp}`;
    const person = `Ada ${stamp}`;
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    await menu(page, text("recruitment.nav.openings"));
    await page.getByRole("button", { name: text("recruitment.action.create_opening"), exact: true }).click();
    const creating = page.getByRole("dialog");
    await creating.getByLabel(text("recruitment.field.title"), { exact: true }).fill(title);
    await creating.getByLabel(text("recruitment.field.sought"), { exact: true }).fill("1");
    const created = page.waitForResponse(
      (response) =>
        response.ok() && (response.request().postData()?.includes("recruitment.create_opening") ?? false),
    );
    await creating.getByRole("button", { name: text("recruitment.action.create_opening"), exact: true }).click();
    const opening = (await (await created).json()) as { id: string };
    const heading = page.getByRole("heading", { level: 1 }).filter({ hasText: /ILN-\d{4}-\d{4}/ });
    await expect(heading).toBeVisible();
    const code = ((await heading.innerText()).match(/ILN-\d{4}-\d{4}/) ?? [])[0];
    if (code === undefined) throw new Error("the opening has no number");
    await expect(valueBeside(page, text("recruitment.field.alias"))).toContainText(code.toLowerCase());
    await fits();
    await page.screenshot({ path: test.info().outputPath(`alias-${name}.png`), fullPage: true });

    await call("recruitment.set_survey", {
      opening: opening.id,
      title: `Questions ${stamp}`,
      passScore: 10,
      stage: "interview",
      questions: [
        {
          id: "q1",
          text: "Can you start now?",
          kind: "choice",
          options: ["yes", "no"],
          after: "",
          when: "",
          points: 10,
          correct: "yes",
        },
      ],
    });

    await page.getByRole("button", { name: text("recruitment.action.add_applicant"), exact: true }).click();
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("recruitment.field.name"), { exact: true }).fill(person);
    await adding.getByLabel(text("recruitment.field.email"), { exact: true }).fill(`ada-${stamp}@example.com`);
    await adding.getByRole("button", { name: text("recruitment.action.add_applicant"), exact: true }).click();
    const openedCard = page.getByRole("heading", { level: 1, name: person, exact: true });
    await openedCard.waitFor({ state: "visible", timeout: 10_000 }).catch(() => {});
    if (!(await openedCard.isVisible())) {
      await listMode(page, text);
      await page.getByRole("cell", { name: person, exact: true }).click();
    }
    await expect(openedCard).toBeVisible();

    // Applied, then screening, then the interview, which owns the survey.
    await page.getByRole("button", { name: text("recruitment.action.advance"), exact: true }).click();
    await expect(valueBeside(page, text("recruitment.field.stage"))).toHaveText(text("recruitment.stage.screening"));
    await page.getByRole("button", { name: text("recruitment.action.advance"), exact: true }).click();
    await expect(valueBeside(page, text("recruitment.field.stage"))).toHaveText(text("recruitment.stage.interview"));

    const sent = (await call("recruitment.send_survey", { opening: opening.id })) as {
      rows: { secret: string }[];
    };
    const secret = sent.rows[0]?.secret;
    if (secret === undefined) throw new Error("the survey was not sent");
    const answered = await page.request.post("/api/v1/action", {
      data: {
        surfaceId: "",
        action: "recruitment.survey_answer",
        context: { token: secret, answers: { q1: "yes" } },
      },
    });
    expect(answered.ok(), await answered.text()).toBeTruthy();

    // The open card is the one from before the answer. Open it again.
    await menu(page, text("recruitment.nav.openings"));
    await listMode(page, text);
    await page.getByPlaceholder(text("list.search")).fill(code);
    await listMode(page, text);
    await page.getByRole("cell", { name: code, exact: true }).click();
    await listMode(page, text);
    await page.getByRole("cell", { name: person, exact: true }).click();
    await expect(valueBeside(page, text("recruitment.field.survey_score"))).toContainText("10");
    await expect(valueBeside(page, text("recruitment.field.survey_stage"))).toHaveText(
      text("recruitment.stage.interview"),
    );
    await fits();
    await page.screenshot({ path: test.info().outputPath(`score-${name}.png`), fullPage: true });
  });
}

test("the address with #survey= is the web client's door", async ({ page }) => {
  test.setTimeout(120_000);
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const stamp = unique();
  const title = `Questions ${stamp}`;
  const opening = (await call("recruitment.create_opening", {
    title: `Technician ${stamp}`,
    sought: 1,
  })) as { id: string };
  await call("recruitment.set_survey", {
    opening: opening.id,
    title,
    passScore: 10,
    stage: "interview",
    questions: [
      {
        id: "q1",
        text: "Can you start now?",
        kind: "choice",
        options: ["yes", "no"],
        after: "",
        when: "",
        points: 10,
        correct: "yes",
      },
    ],
  });
  const applicant = (await call("recruitment.add_applicant", {
    opening: opening.id,
    name: `Ada ${stamp}`,
    email: `ada-${stamp}@example.com`,
  })) as { id: string; version: number };
  let card = applicant;
  for (let step = 0; step < 2; step += 1) {
    await call("recruitment.advance", { id: card.id, version: card.version });
    card = (await call("recruitment.applicant", { id: card.id })) as { id: string; version: number };
  }
  const sent = (await call("recruitment.send_survey", { opening: opening.id })) as {
    rows: { secret: string }[];
  };
  const secret = sent.rows[0]?.secret;
  if (secret === undefined) throw new Error("the survey was not sent");
  const link = new URL(`/#survey=${secret}`, page.url()).href;
  const target = new URL(link);
  target.searchParams.set("walk", unique());

  await page.goto(target.href);
  await expect(page.getByRole("heading", { name: title, exact: true })).toBeVisible({
    timeout: 15_000,
  });
  expect(page.url()).not.toContain("#survey=");
  await expect(page.getByText("Can you start now?")).toBeVisible();
  await page.getByLabel("Can you start now?").selectOption("yes");
  await page.getByRole("button", { name: text("recruitment.action.answer_survey"), exact: true }).click();
  await expect(page.getByText(text("recruitment.survey_thank_you"))).toBeVisible();
});
