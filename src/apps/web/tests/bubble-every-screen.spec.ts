import { expect, test, type Page } from "@playwright/test";
import { atTheEndClearOfTheBubble, lastElementInMain } from "./bubble";
import { labels, revealEntry, signIn } from "./session";

// YerlyBot on every screen a signed-in person may open (spec 036). The
// server's own answer names the menu, and each of its screens is opened at a
// phone's width and a laptop's. On each one the bubble is drawn, and the
// element at the bottom of the page stays fully in view and clear of it.
// Photographed, so a person can look at what the walk saw.

type NavEntry = { screen: string; label: string };

test("the bubble is on every screen of a signed-in person", async ({ page }) => {
  test.setTimeout(1_200_000);
  await page.setViewportSize({ width: 390, height: 844 });
  const token = await signIn(page);
  const text = await labels(page);
  const described = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action: "shell.describe", context: {} },
  });
  expect(described.ok(), await described.text()).toBeTruthy();
  const nav = ((await described.json()) as { nav?: NavEntry[] }).nav ?? [];
  expect(nav.length, "the menu is empty").toBeGreaterThan(0);

  /** The menu, opening the phone's drawer and any folded group. */
  const theMenu = async () => {
    const menu = page.getByRole("navigation", { name: text("shell.menu") });
    if (!(await menu.isVisible())) {
      await page.getByRole("button", { name: text("shell.menu"), exact: true }).click();
      await expect(menu).toBeVisible();
    }
    for (;;) {
      const folded = menu.locator('button[aria-expanded="false"]');
      if ((await folded.count()) === 0) break;
      await folded.first().click();
    }
    return menu;
  };

  const safe = (screen: string) => screen.replace(/^screen:/, "").replace(/[^a-z0-9._-]+/gi, "-");

  for (const [width, height, name] of [
    [390, 844, "phone"],
    [1280, 800, "desktop"],
  ] as const) {
    await page.setViewportSize({ width, height });
    for (const entry of nav) {
      await test.step(`${entry.screen} (${name})`, async () => {
        // The phone's drawer closes as the screen opens, and a hidden menu
        // has no accessible role. The drawer's button itself stays in the
        // page at every width, so it says which screen is open; the one
        // pressed is the menu's that shows, from 1024 px in its group's panel
        // (spec 213).
        const screenId = entry.screen.replace(/^screen:/, "");
        const marker = page.locator(`aside button[data-tour="${screenId}"]`).last();
        const button = page
          .getByRole("navigation", { name: text("shell.menu") })
          .locator(`button[data-tour="${screenId}"]`)
          .first();
        // A press that lands while the last screen's drawer is still closing
        // is lost; the menu is opened again rather than the screen skipped.
        let opened = false;
        for (let attempt = 0; attempt < 3 && !opened; attempt += 1) {
          await theMenu();
          await revealEntry(page, button);
          await button.scrollIntoViewIfNeeded();
          await button.click();
          // The screen is on display when its own menu entry says so. Without
          // this the walk read the previous screen: an empty main area is not
          // busy either.
          try {
            await expect(marker).toHaveAttribute("aria-current", "page", { timeout: 10_000 });
            opened = true;
          } catch (error) {
            if (attempt >= 2) throw error;
          }
        }
        await expect(page.locator("main [aria-busy='true']")).toHaveCount(0, { timeout: 20_000 });
        await expect(page.locator("[data-tour=bubble]")).toBeVisible();

        const target = await lastElementInMain(page);
        await atTheEndClearOfTheBubble(page, target, { mustScroll: false });
        await page.screenshot({ path: test.info().outputPath(`bubble-${safe(entry.screen)}-${name}.png`) });
      });
    }
  }
});
