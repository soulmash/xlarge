import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unfold, unique } from "./session";

// Objectives and key results (spec 124), walked at a phone's width and a
// laptop's and photographed: an objective for a quarter, two key results at
// half and whole making three quarters, a value written, and the objective
// achieved. The moves, a count down, a removal twice and two workspaces are
// `okr/tests/rules.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`an objective at three quarters, then achieved (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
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

    // An objective for a quarter.
    const title = `Turn samples round faster ${stamp}`;
    await menu(page, text("okr.nav.objectives"));
    await press(page.getByRole("button", { name: text("okr.action.create"), exact: true }));
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("okr.field.title"), { exact: true }).fill(title);
    await writing.getByLabel(text("okr.field.period"), { exact: true }).fill("2026-Q4");
    await writing.getByRole("button", { name: text("okr.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();

    // Two key results: halfway and whole.
    const add = async (what: string, target: string, now: string) => {
      await press(page.getByRole("button", { name: text("okr.action.add_key_result"), exact: true }));
      const adding = page.getByRole("dialog");
      await adding.getByLabel(text("okr.field.key_result"), { exact: true }).fill(what);
      await adding.getByLabel(text("okr.field.start"), { exact: true }).fill("0");
      await adding.getByLabel(text("okr.field.target"), { exact: true }).fill(target);
      await adding.getByLabel(text("okr.field.current"), { exact: true }).fill(now);
      await adding.getByRole("button", { name: text("okr.action.add_key_result"), exact: true }).click();
      await expect(page.getByRole("cell", { name: what, exact: true })).toBeVisible();
    };
    const reports = `Reports within three days ${stamp}`;
    await add(reports, "10", "5");
    await add(`Complaints answered ${stamp}`, "4", "4");
    const listed = await call("okr.list", { query: stamp, state: "all" });
    expect(Number(listed.rows[0].percent)).toBe(75);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`objective-${name}.png`), fullPage: true });

    // A value written: the first one whole too.
    await page.getByRole("cell", { name: reports, exact: true }).click();
    await press(page.getByRole("button", { name: text("okr.action.record_value"), exact: true }));
    const recording = page.getByRole("dialog");
    await recording.getByLabel(text("okr.field.value"), { exact: true }).fill("10");
    await recording.getByRole("button", { name: text("okr.action.record_value"), exact: true }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    const shown = await call("okr.get", { id: listed.rows[0].id });
    expect(Number(shown.percent)).toBe(100);
    await fits();

    // Achieved.
    await page.goBack();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await press(page.getByRole("button", { name: text("okr.action.achieve"), exact: true }));
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(await unfold(page.getByRole("button", { name: text("okr.action.reactivate"), exact: true }))).toBeVisible();
    await fits();
  });
}
