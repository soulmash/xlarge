import { expect, test, type Page } from "@playwright/test";
import { openEntry, openSettings, pickLanguage, signIn } from "../tests/session";

// The "before" and "after" pictures of the visual overhaul (spec 213): five
// screens every module shares a shape with, light and dark at a laptop's
// width, and two at a phone's, 390 and 360 px wide. In Turkish, English and
// German, which together hold the longest words the dictionary has.
// `just screenshots <label> overhaul` runs it, and the pictures land in
// target/screenshots/<label>/ to be put beside another set: Turkish under
// the names "before" used, English and German with -en and -de after them.
// The screens are core ones, so the walk runs in a clone of the community
// core alone.
//
// It checks what spec 213 asks of every screen, and says all it found at the
// end, so one word that does not fit costs no picture: a button, a tab and
// a table heading never clip (their scroll width is not more than their
// width), a menu entry that is cut has its whole name on hover, and a phone's
// page never scrolls sideways.
//
// One device pixel per CSS pixel keeps each picture small enough to sit beside
// the spec's "before" pictures when a phase copies its set there.

test.use({ deviceScaleFactor: 1 });

type Row = { id: string; [key: string]: unknown };
type Words = (code: string) => string;

/** The languages the walk runs in, Turkish first, as "before" was taken. */
const LANGUAGES = ["tr", "en", "de"] as const;

/** One language's dictionary, from the server, so no walk carries a second one. */
async function words(page: Page, language: string): Promise<Words> {
  const response = await page.request.get(`/api/v1/i18n/${language}`);
  const dictionary: Record<string, string> = await response.json();
  return (code) => {
    const text = dictionary[code];
    if (text === undefined) throw new Error(`the ${language} dictionary has no text for ${code}`);
    return text;
  };
}

/** Open a menu entry by its words in the language on screen: the long menu,
 *  and the phone's drawer when that is where the entry lives. */
async function open(page: Page, say: Words, code: string): Promise<void> {
  await openEntry(page, say(code), say);
}

/** What does not fit on the page as it is drawn: spec 213's "Text length". */
async function clipped(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const found: string[] = [];
    const shown = (element: HTMLElement) => element.checkVisibility() && element.clientWidth > 0;
    const words = (element: Element) => (element.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 60);
    // A button, a tab and a table heading show every word they hold.
    for (const element of document.querySelectorAll<HTMLElement>(
      'button, [role="tab"], th, [role="columnheader"]',
    )) {
      if (!shown(element) || element.closest("nav")) continue;
      if (element.scrollWidth > element.clientWidth + 1) {
        found.push(`${element.tagName.toLowerCase()} "${words(element)}" is ${element.scrollWidth} px in ${element.clientWidth}`);
      }
    }
    // An entry in a menu or a breadcrumb may be cut, if its whole name is there
    // on hover.
    for (const element of document.querySelectorAll<HTMLElement>("nav *")) {
      if (!shown(element) || getComputedStyle(element).overflowX === "visible") continue;
      if (element.scrollWidth <= element.clientWidth + 1) continue;
      const name = words(element);
      if (name === "") continue;
      const hover = element.closest<HTMLElement>("[title]")?.title ?? "";
      const where = element.closest("nav")?.getAttribute("aria-label") ?? "nav";
      if (!hover.includes(name)) found.push(`"${name}" in ${where} is cut, and no title has its whole name`);
    }
    return found;
  });
}

/** How far the page scrolls sideways; nothing, on a phone. */
async function sideways(page: Page): Promise<number> {
  return page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
}

async function shoot(page: Page, name: string): Promise<void> {
  const out = String(test.info().config.metadata.shots ?? "../../../target/screenshots/now");
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(400);
  await page.screenshot({ path: `${out}/${name}.png` });
}

/** A day in the workspace's timezone, `days` from today. */
function day(days: number): string {
  const at = new Date(Date.now() + days * 86_400_000);
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Istanbul" }).format(at);
}

test("five screens, light, dark and on a phone, in Turkish, English and German", async ({ page }) => {
  test.setTimeout(600_000);
  const token = await signIn(page);
  const act = async (action: string, context: Record<string, unknown>): Promise<Row> => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return (await answer.json()) as Row;
  };

  // A small business's customers and suppliers, with names a Turkish
  // business would use.
  // turkish-on-purpose: the names a person at the counter writes on the form.
  const partners = [
    { name: "Beyaz Su Ltd.", kind: "customer" },
    { name: "Kadıköy Belediyesi", kind: "customer" },
    { name: "Ak Gıda A.Ş.", kind: "customer" },
    { name: "Ege Kimya Tedarik", kind: "supplier" },
    { name: "Köy Çeşmesi Kooperatifi", kind: "customer" },
  ];
  for (const partner of partners) await act("partners.create", partner);
  const listed = partners[2]!.name;

  // Instruments under calibration: one overdue, one due soon, three in date,
  // so the list carries more than one state.
  // turkish-on-purpose: a Turkish laboratory's names for its instruments.
  const instruments = [
    { code: "TER-01", name: "Analitik terazi", calibratedOn: day(-366), dueOn: day(-1) },
    { code: "PH-02", name: "pH metre", calibratedOn: day(-350), dueOn: day(15) },
    { code: "ETV-03", name: "Etüv 105 °C", calibratedOn: day(-30), dueOn: day(335) },
    { code: "SPK-04", name: "UV-Vis spektrofotometre", calibratedOn: day(-90), dueOn: day(275) },
    { code: "PPT-05", name: "Otomatik pipet seti", calibratedOn: day(-10), dueOn: day(170) },
  ];
  for (const instrument of instruments) {
    await act("equipment.create", { code: instrument.code, name: instrument.name });
    await act("calibration.enrol", { equipment: instrument.code, intervalDays: 365 });
    await act("calibration.record", {
      equipment: instrument.code,
      calibratedOn: instrument.calibratedOn,
      dueOn: instrument.dueOn,
      outcome: "pass",
    });
  }

  // What did not fit, and the pictures it was seen in: a menu is on every one.
  const findings = new Map<string, string[]>();
  const note = (where: string, found: string) => findings.set(found, [...(findings.get(found) ?? []), where]);
  const check = async (where: string) => {
    for (const found of await clipped(page)) note(where, found);
  };

  let previous: Words | null = null;
  for (const language of LANGUAGES) {
    const say = await words(page, language);
    const after = language === "tr" ? "" : `-${language}`;
    await page.emulateMedia({ colorScheme: "light" });
    await page.setViewportSize({ width: 1280, height: 800 });
    if (previous) {
      await page.goto("/");
      await expect(page.getByRole("button", { name: previous("shell.account"), exact: true })).toBeVisible();
      await pickLanguage(page, language, previous("shell.settings"));
      await expect(page.getByRole("button", { name: say("shell.account"), exact: true })).toBeVisible();
    }

    for (const scheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme: scheme });

      // 1. The summary: Today.
      await page.goto("/");
      await open(page, say, "shell.nav.dashboard");
      await expect(page.getByRole("heading", { name: say("shell.nav.dashboard") }).first()).toBeVisible();
      await shoot(page, `1-today-${scheme}${after}`);
      await check(`${language} 1-today-${scheme}`);

      // 2. A list.
      await open(page, say, "partners.nav.partners");
      await expect(page.getByRole("cell", { name: listed })).toBeVisible();
      await shoot(page, `2-list-${scheme}${after}`);
      await check(`${language} 2-list-${scheme}`);

      // 3. A record's form.
      await page.getByRole("button", { name: say("partners.action.create") }).click();
      await expect(page.getByLabel(say("partners.field.name"))).toBeVisible();
      await shoot(page, `3-form-${scheme}${after}`);
      await check(`${language} 3-form-${scheme}`);

      // 4. The screen closest to a laboratory's: instruments and their
      //    calibration state.
      await page.goto("/");
      await open(page, say, "calibration.nav.calibrations");
      await expect(page.getByRole("heading", { name: say("calibration.title.list") }).first()).toBeVisible();
      await expect(page.getByRole("row", { name: /TER-01/ })).toBeVisible();
      await shoot(page, `4-calibration-${scheme}${after}`);
      await check(`${language} 4-calibration-${scheme}`);

      // 5. Settings: the corner's panel.
      await openSettings(page, say("shell.settings"));
      await shoot(page, `5-settings-${scheme}${after}`);
      await check(`${language} 5-settings-${scheme}`);
      await page.keyboard.press("Escape");
    }

    // A phone: the list and the calibration screen at 390 and 360 px.
    await page.emulateMedia({ colorScheme: "light" });
    for (const width of [390, 360]) {
      const phone = width === 390 ? "phone" : `phone-${width}`;
      await page.setViewportSize({ width, height: 844 });
      await page.goto("/");
      await open(page, say, "partners.nav.partners");
      await expect(page.getByRole("cell", { name: listed })).toBeVisible();
      await shoot(page, `2-list-${phone}${after}`);
      await check(`${language} 2-list-${phone}`);
      if ((await sideways(page)) > 0) note(`${language} 2-list-${phone}`, "the page scrolls sideways");
      await page.goto("/");
      await open(page, say, "calibration.nav.calibrations");
      await expect(page.getByRole("row", { name: /TER-01/ })).toBeVisible();
      await shoot(page, `4-calibration-${phone}${after}`);
      await check(`${language} 4-calibration-${phone}`);
      if ((await sideways(page)) > 0) note(`${language} 4-calibration-${phone}`, "the page scrolls sideways");
    }
    previous = say;
  }

  // Every picture is taken; then what did not fit, all of it at once.
  const said = [...findings].map(([found, seen]) =>
    seen.length === 1 ? `${found} (${seen[0]})` : `${found} (${seen[0]} and ${seen.length - 1} more)`,
  );
  expect(said, "words that do not fit (spec 213, Text length and Phone)").toEqual([]);
});
