import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, pickLanguage, signIn } from "../tests/session";

// Pictures of the menu (spec 213, phase 1 lane B): the rail and its panel at
// a laptop's width, light and dark, the panel over the page at 1100 px, and
// the drawer on a phone, in Turkish, English and German, the three that hold
// the longest words. `just screenshots <label> menu` runs only this walk.

test.use({ deviceScaleFactor: 1 });

type Words = (code: string) => string;

async function words(page: Page, language: string): Promise<Words> {
  const dictionary: Record<string, string> = await (await page.request.get(`/api/v1/i18n/${language}`)).json();
  return (code) => dictionary[code] ?? code;
}

async function shoot(page: Page, name: string): Promise<void> {
  const out = String(test.info().config.metadata.shots ?? "../../../target/screenshots/now");
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${out}/${name}.png` });
}

test("the menu in three languages, at a desk, a small laptop and a phone", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  const turkish = await labels(page);
  await openEntry(page, turkish("partners.nav.partners"));
  await expect(page.getByRole("heading", { name: turkish("partners.title.list") })).toBeVisible();

  let settings = turkish("shell.settings");
  for (const language of ["tr", "en", "de"] as const) {
    if (language !== "tr") {
      await page.setViewportSize({ width: 1280, height: 800 });
      await pickLanguage(page, language, settings);
    }
    const text = await words(page, language);
    settings = text("shell.settings");
    const rail = page.getByRole("toolbar", { name: text("shell.menu_groups") });
    const menu = page.getByRole("navigation", { name: text("shell.menu") });
    const commercial = rail.getByRole("button", { name: text("shell.group.commercial"), exact: true });

    for (const scheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: scheme });
      await page.setViewportSize({ width: 1280, height: 800 });
      await expect(menu).toBeVisible();
      await shoot(page, `menu-${language}-1280-${scheme}`);
    }
    await page.emulateMedia({ colorScheme: "light" });

    // The rail alone, and a group's panel over the page.
    await page.setViewportSize({ width: 1100, height: 800 });
    await expect(menu).toBeHidden();
    await commercial.click();
    await expect(menu).toBeVisible();
    await shoot(page, `menu-${language}-1100-open`);
    await page.keyboard.press("Escape");
    await expect(menu).toBeHidden();

    // The phone's drawer, open.
    await page.setViewportSize({ width: 390, height: 844 });
    await page.getByRole("button", { name: text("shell.menu"), exact: true }).click();
    await expect(menu).toBeVisible();
    await shoot(page, `menu-${language}-390-drawer`);
    await page.keyboard.press("Escape");
    await expect(menu).toBeHidden();
  }
});
