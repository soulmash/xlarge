import { expect, test, type Locator, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// The route below answers every action the screen asks; leave nothing in flight
// when the test ends, or Playwright reports the last fetch as an error.
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: "ignoreErrors" });
});

// The fourth chart kind from the keyboard and to a screen reader (spec 213,
// phase 3, acceptance). `charts.spec.ts` walks the donut on Today and the bars
// and line on the energy screen: every mark is a stop for Tab, named with its
// label and its value, and the table opens with Enter on the named summary.
// This file adds the kind with no marks. No core surface draws a sparkline
// since the laboratory left the core (spec 207), so each walk asks a real
// chart to draw as one: the points, their labels and their values are still
// from the screen. A sparkline is one `role="img"` picture whose accessible
// name holds every label and value in order, and it has no marks to Tab
// through and no table to open (spec 038 keeps those off the small line).

function actions(page: Page, token: string) {
  return async (action: string, context: Record<string, unknown>) => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return answer.json();
  };
}

/** Every object in an answer, depth first. */
function each(node: unknown, visit: (object: Record<string, unknown>) => void): void {
  if (Array.isArray(node)) {
    for (const item of node) each(item, visit);
  } else if (node !== null && typeof node === "object") {
    visit(node as Record<string, unknown>);
    for (const item of Object.values(node)) each(item, visit);
  }
}

/** Draw the named chart as a sparkline before the client reads it: only the
 *  kind changes, the points and the drawing are the real ones. */
async function drawAsSparkline(page: Page, includes: string, from: string): Promise<void> {
  await page.route("**/api/v1/action", async (route) => {
    const response = await route.fetch();
    const body = await response.text();
    if (!body.includes(includes)) {
      await route.fulfill({ response, body });
      return;
    }
    const answer: unknown = JSON.parse(body);
    each(answer, (object) => {
      if (object.kind === from) object.kind = "sparkline";
    });
    await route.fulfill({ response, json: answer });
  });
}

/** The one picture a sparkline is: named with every label and value, and with
 *  nothing to Tab to and no table to open. */
async function oneNamedPicture(chart: Locator, name: string | RegExp, points: number): Promise<void> {
  await expect(chart).toBeVisible();
  const picture = chart.getByRole("img");
  await expect(picture).toHaveCount(1);
  const said = (await picture.getAttribute("aria-label")) ?? "";
  if (typeof name === "string") expect(said, "the label and value of the point").toContain(name);
  else expect(said, "a label and a value").toMatch(name);
  expect(said.split(", ").length, "every point in the one name").toBeGreaterThanOrEqual(points);
  await expect(picture).toHaveAccessibleName(said);
  await expect(chart.locator(".xl-chart-mark"), "a sparkline has no mark to focus").toHaveCount(0);
  await expect(chart.getByRole("table"), "a sparkline has no table").toHaveCount(0);
  await expect(chart.locator("summary"), "and no numbers control").toHaveCount(0);
}

test("a sparkline on Today is one named picture, with no marks to Tab through", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const act = actions(page, token);
  const stamp = unique();
  const code = `SPARK-${stamp}`;
  await act("equipment.create", { code, name: `Sparkline ${stamp}` });
  await act("calibration.enrol", { equipment: code, intervalDays: 365 });
  const figures = await act("calibration.figures", {});
  const points = (figures.byStatus as unknown[]).length;
  expect(points, "the chart has points to name").toBeGreaterThan(0);

  await drawAsSparkline(page, "calibration.title.by_status", "donut");
  await page.goto("/");
  const chart = page.getByRole("figure").filter({ hasText: text("calibration.title.by_status") });
  await oneNamedPicture(chart, `${text("calibration.status.missing")}: `, points);
});

test("a sparkline on the energy screen is one named picture, with no marks to Tab through", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  const token = await signIn(page);
  const text = await labels(page);
  const act = actions(page, token);
  const stamp = unique();
  const made = await act("equipment.create", {
    code: `SPARK-METER-${stamp}`,
    name: `Sparkline meter ${stamp}`,
    meterUnit: "kwh",
  });
  for (const value of ["1000", "1100", "1250.5"]) await act("equipment.record_reading", { id: made.id, value });

  await drawAsSparkline(page, "equipment.title.energy_by_month", "bars");
  await openEntry(page, text("equipment.nav.energy"), text);
  const chart = page.getByRole("figure").filter({ hasText: text("equipment.title.energy_by_month") });
  await oneNamedPicture(chart, /^.+: \S/, 12);
});
