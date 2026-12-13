import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { labels } from "./session";

// A business buying XL (the company's site spec, part B). yerly.tech is not in
// this stack, so the walk starts at this web's front page. The suite's
// server is one workspace: it is not the hosted front door, and sign-up is
// closed. A visitor with no account sees the sign-in screen. The catalog
// still answers, and the page does not draw it. The finding is
// the private xl-business journey notes. The steps after that are skipped for that
// reason. Nothing here stands a door in or turns plans on.

test.setTimeout(120_000);

/** yerly.tech's XL price page. This stack does not open it. The browser
 *  only sends it as the referrer, the way a visitor who left that page would. */
const FROM_THE_PRICE_PAGE = "https://yerly.tech/xl/fiyat/";

/** axe 4.14 has no `wcag22a` tag. WCAG 2.2 A is the 2.0 and 2.1 A rules,
 *  and 2.2 AA is `wcag22aa`. Same list as the accessibility walk. */
const TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

const GAP =
  "stops after the front page: this server is not the hosted front door and sign-up is closed, so there is no app list to pick from";

/** Serious and critical axe violations, as `screen: rule selector`. A
 *  moderate or minor one is not a finding of this walk. */
async function seriousOn(page: Page, screen: string): Promise<string[]> {
  const found = await new AxeBuilder({ page }).withTags(TAGS).analyze();
  const lines: string[] = [];
  for (const violation of found.violations) {
    if (violation.impact !== "serious" && violation.impact !== "critical") continue;
    for (const node of violation.nodes) {
      lines.push(`${screen}: ${violation.id} ${node.target.join(" ")}`);
    }
  }
  return lines;
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a business opens the front page with no account (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    // One load. A second one would name this site as the referrer.
    await page.goto("/", { referer: FROM_THE_PRICE_PAGE });
    const text = await labels(page);
    await expect(page.getByLabel(text("auth.field.email"))).toBeVisible({ timeout: 15_000 });
    expect(await page.evaluate(() => document.referrer)).toBe(FROM_THE_PRICE_PAGE);
    expect(await page.evaluate(() => window.sessionStorage.getItem("xlarge.session"))).toBeNull();

    const door = await page.request.get("/api/v1/demo");
    expect(door.ok()).toBeTruthy();
    expect(((await door.json()) as { frontDoor?: boolean }).frontDoor).toBe(false);
    const signUp = await page.request.get("/api/v1/sign-up");
    expect(signUp.ok()).toBeTruthy();
    expect(await signUp.json()).toEqual({ closed: true });
    const catalog = await page.request.get("/api/v1/apps");
    expect(catalog.ok()).toBeTruthy();
    const apps = ((await catalog.json()) as { apps?: unknown[] }).apps;
    expect(Array.isArray(apps) && apps.length > 0).toBe(true);

    await expect(page.getByRole("heading", { level: 1, name: text("site.nav.apps") })).toHaveCount(0);
    await expect(page.getByRole("region", { name: text("sign_up.page.title") })).toHaveCount(0);
    await expect(page.getByRole("checkbox")).toHaveCount(0);

    const found: string[] = [];
    found.push(...(await seriousOn(page, `sign-in ${name}`)));

    // The apps page and the try form are hashes on `/`, because this server
    // does not serve those paths. Neither hash leaves the sign-in screen.
    for (const hash of ["#apps", "#try"] as const) {
      await page.goto(`/${hash}`, { referer: FROM_THE_PRICE_PAGE });
      await expect(page.getByLabel(text("auth.field.email"))).toBeVisible();
      await expect(page.getByRole("heading", { level: 1, name: text("site.nav.apps") })).toHaveCount(0);
      await expect(page.getByRole("region", { name: text("sign_up.page.title") })).toHaveCount(0);
      await expect(page.getByRole("checkbox")).toHaveCount(0);
      found.push(...(await seriousOn(page, `sign-in ${hash} ${name}`)));
    }

    expect(found, `serious axe findings to list in the private xl-business journey notes:\n${found.join("\n")}`).toEqual(
      [],
    );
  });

  test(`browses the apps, keeps the pick, opens the trial, pays a month and asks for a year (${name})`, async () => {
    test.skip(true, GAP);
  });
}
