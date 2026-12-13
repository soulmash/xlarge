import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { doorOffers, frontDoor, labels, openEntry, openSettings, signIn } from "./session";

/**
 * Accessibility (the company's site spec): axe-core on the screens a visitor and
 * an owner see, WCAG 2.2 A and AA, at a phone's width and a laptop's. A
 * violation fails the run. An exception is written in `ACCEPTED` with its
 * reason, as yerly's scan does. axe 4.14 has no `wcag22a` tag. WCAG 2.2 A
 * is the 2.0 and 2.1 A rules, and 2.2 AA is `wcag22aa`.
 *
 * None are accepted. The faint text was under 4.5:1 and the token was
 * darkened; labels and names on these screens were already present.
 */

const TAGS = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

/** Rules an exception is made for, each with its reason. */
const ACCEPTED: Record<string, string> = {};

test.setTimeout(120_000);

async function scan(page: Page, screen: string): Promise<void> {
  const found = await new AxeBuilder({ page }).withTags(TAGS).analyze();
  const broken = found.violations
    .filter((violation) => !(violation.id in ACCEPTED))
    .map((violation) => ({
      rule: violation.id,
      impact: violation.impact,
      help: violation.help,
      where: violation.nodes
        .slice(0, 4)
        .map(
          (node) =>
            `${node.target.join(" ")} — ${node.failureSummary?.split("\n")[1]?.trim() ?? ""}`,
        ),
    }));
  expect(broken, `${screen}: ${JSON.stringify(broken, null, 2)}`).toEqual([]);
}

async function signUpStandsIn(page: Page): Promise<void> {
  const offers = await doorOffers(page);
  await page.route("**/api/v1/demo", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: frontDoor(offers) });
    return route.fulfill({ status: 400, json: { code: "demo.not_here" } });
  });
  await page.route("**/api/v1/sign-up", (route) => {
    if (route.request().method() !== "GET") return route.continue();
    return route.fulfill({
      json: {
        terms: "2026-10",
        legal: "https://legal.example",
        domain: "xl.example",
        kinds: ["cafe"],
        full: false,
        minutes: 10,
        plans: true,
        appLimit: 2,
        kindApps: { cafe: ["pos", "stock"] },
        // turkish-on-purpose: a module's name in each language, as the server sends it.
        apps: [
          { key: "pos", edition: "community", name: { tr: "Hızlı Satış", en: "Point of sale", de: "Kasse" } },
          { key: "stock", edition: "community", name: { tr: "Stok", en: "Stock", de: "Lager" } },
          { key: "sales", edition: "community", name: { tr: "Satış", en: "Sales", de: "Verkauf" } },
        ],
      },
    });
  });
}

/** What the scan finds that is serious or critical (spec 213, phase 2). */
async function serious(page: Page, screen: string): Promise<void> {
  const found = await new AxeBuilder({ page }).withTags(TAGS).analyze();
  const broken = found.violations
    .filter((violation) => violation.impact === "serious" || violation.impact === "critical")
    .filter((violation) => !(violation.id in ACCEPTED))
    .map((violation) => ({
      rule: violation.id,
      impact: violation.impact,
      where: violation.nodes.slice(0, 4).map((node) => node.target.join(" ")),
    }));
  expect(broken, `${screen}: ${JSON.stringify(broken, null, 2)}`).toEqual([]);
}

// Spec 213's five screens (Today, Cariler, Yeni cari, Kalibrasyon, Settings),
// in both themes and both densities, at a laptop's size.
for (const scheme of ["light", "dark"] as const) {
  for (const density of ["comfortable", "compact"] as const) {
    test(`the overhaul's five screens (${scheme}, ${density})`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.emulateMedia({ colorScheme: scheme });
      await page.addInitScript(
        ([theme, kept]) => {
          localStorage.setItem("xlarge.theme", theme);
          localStorage.setItem("xlarge.density", kept);
        },
        [scheme, density] as const,
      );
      const token = await signIn(page);
      const text = await labels(page);
      const code = `AX${Date.now().toString(36).slice(-6)}`;
      for (const [action, context] of [
        ["equipment.create", { code, name: "Axe instrument" }],
        ["calibration.enrol", { equipment: code, intervalDays: 365 }],
      ] as const) {
        const answer = await page.request.post("/api/v1/action", {
          headers: { authorization: `Bearer ${token}` },
          data: { surfaceId: "", action, context },
        });
        expect(answer.ok(), await answer.text()).toBeTruthy();
      }
      const html = page.locator("html");
      if (scheme === "dark") await expect(html).toHaveClass(/\bdark\b/);
      if (density === "compact") await expect(html).toHaveClass(/\bcompact\b/);
      const at = `${scheme} ${density}`;

      await openEntry(page, text("shell.nav.dashboard"));
      await expect(page.getByRole("heading", { name: text("shell.nav.dashboard") }).first()).toBeVisible();
      await expect(page.locator("main [aria-busy='true']")).toHaveCount(0);
      await serious(page, `Today ${at}`);

      await openEntry(page, text("partners.nav.partners"));
      await expect(page.getByRole("heading", { name: text("partners.title.list") })).toBeVisible();
      await expect(page.locator("main [aria-busy='true']")).toHaveCount(0);
      await serious(page, `Cariler ${at}`);

      await page.getByRole("button", { name: text("partners.action.create"), exact: true }).click();
      await expect(page.getByLabel(text("partners.field.name"))).toBeVisible();
      await serious(page, `Yeni cari ${at}`);

      await openEntry(page, text("calibration.nav.calibrations"));
      await expect(page.getByRole("heading", { name: text("calibration.title.list") }).first()).toBeVisible();
      await expect(page.locator("main [aria-busy='true']")).toHaveCount(0);
      await serious(page, `Kalibrasyon ${at}`);

      await openSettings(page, text("shell.settings"));
      await serious(page, `Settings ${at}`);
    });
  }
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the public front page (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const offers = await doorOffers(page);
    const text = await labels(page);
    await page.route("**/api/v1/demo", (route) => {
      if (route.request().method() === "GET") return route.fulfill({ json: frontDoor(offers) });
      return route.fulfill({ status: 400, json: { code: "demo.not_here" } });
    });
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible({
      timeout: 15_000,
    });
    await scan(page, `front ${name}`);
  });

  test(`sign-in (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const text = await labels(page);
    await page.goto("/");
    await expect(page.getByLabel(text("auth.field.email"))).toBeVisible();
    await scan(page, `sign-in ${name}`);
  });

  test(`sign-up (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const text = await labels(page);
    await signUpStandsIn(page);
    await page.goto("/try");
    await expect(page.getByRole("region", { name: text("sign_up.page.title") })).toBeVisible({
      timeout: 15_000,
    });
    await scan(page, `sign-up ${name}`);
  });

  test(`the subscription screen (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    await openEntry(page, text("workspace.nav.subscription"));
    await expect(
      page.getByRole("heading", { name: text("workspace.title.subscription") }).first(),
    ).toBeVisible();
    await scan(page, `subscription ${name}`);
  });

  test(`partners and products (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    await openEntry(page, text("partners.nav.partners"));
    await expect(page.getByRole("heading", { name: text("partners.title.list") })).toBeVisible();
    await scan(page, `partners ${name}`);
    await openEntry(page, text("products.nav.products"));
    await expect(page.getByRole("heading", { name: text("products.title.list") })).toBeVisible();
    await scan(page, `products ${name}`);
  });
}
