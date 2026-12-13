import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { doorOffers, frontDoor, labels, pickLanguage, type DoorOffer } from "./session";

// The front page follows the kind (spec 145). The product
// line and the headline stay neutral. The sentence, the highlights, today's
// apps and the button come from the door's offers, the kind's own app first.
// The today card is as tall as its rows, at a phone's width and a laptop's:
// three apps do not sit over a tall empty area, and a long list is not cut
// off. Pictures of every kind land in the walk's folder.

test.setTimeout(360_000);

const KINDS = ["manufacturing", "cafe", "workshop", "general"] as const;
const SHOTS = join(process.cwd(), "..", "..", "..", "target", "screenshots", "walk-145-1");

function offerOf(offers: DoorOffer[], key: string): DoorOffer {
  const found = offers.find((offer) => offer.key === key);
  if (!found) throw new Error(`the door has no offer for ${key}`);
  return found;
}

async function say(page: Page, language: string): Promise<(code: string) => string> {
  const response = await page.request.get(`/api/v1/i18n/${language}`);
  const dictionary = (await response.json()) as Record<string, string>;
  return (code) => {
    const text = dictionary[code];
    if (text === undefined) throw new Error(`${language} has no text for ${code}`);
    return text;
  };
}

/** Pixels from the last app row to the button under it. Padding and the
 *  divider only: a fixed list height left a tall empty area under three rows. */
async function spaceUnderRows(page: Page, listName: string): Promise<number> {
  const list = page.getByRole("list", { name: listName });
  return list.evaluate((el) => {
    const last = el.querySelector("li:last-child");
    const button = el.parentElement?.querySelector("button");
    if (!last || !button) return 9999;
    return Math.round(button.getBoundingClientRect().top - last.getBoundingClientRect().bottom);
  });
}

test("each kind has its own sentence, list and button, and the today card fits its rows", async ({ page }) => {
  const offers = await doorOffers(page);
  const text = await labels(page);
  expect(offers[0]?.key).toBe("manufacturing");
  // turkish-on-purpose: the neutral headline is the sentence this page is measured against.
  expect(text("demo.page.title")).toBe("İşletmeniz için tek platform");
  expect(text("demo.page.tagline")).toBe(text("demo.page.title"));
  // The kind's own app is what the list shows first. A general business keeps
  // the order its modules were written in.
  expect(offerOf(offers, "manufacturing").apps[0]?.key).toBe("manufacturing");
  expect(offerOf(offers, "cafe").apps[0]?.key).toBe("pos");
  expect(offerOf(offers, "retail").apps[0]?.key).toBe("pos");
  expect(offerOf(offers, "services").apps[0]?.key).toBe("service");
  expect(offerOf(offers, "general").apps.map((row) => row.key)).toEqual(["stock", "sales", "purchase"]);
  expect(offerOf(offers, "cafe").apps.map((row) => row.key)).not.toEqual(
    offerOf(offers, "manufacturing").apps.map((row) => row.key),
  );
  expect(offerOf(offers, "workshop").apps.map((row) => row.key)).not.toEqual(
    offerOf(offers, "cafe").apps.map((row) => row.key),
  );

  await page.route("**/api/v1/demo", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: frontDoor(offers) });
    return route.fulfill({ json: {} });
  });

  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible();
  await expect(page.getByRole("radiogroup", { name: text("demo.page.sector") })).toBeVisible();
  const manufacturing = page.getByRole("radio", { name: text("demo.sector.manufacturing") });
  await expect(manufacturing).toHaveAttribute("aria-checked", "true");
  // turkish-on-purpose: "later" is refused in the language the page opens in.
  await expect(page.getByText("yakında")).toHaveCount(0);

  for (const key of ["manufacturing", "cafe", "workshop"] as const) {
    const offer = offerOf(offers, key);
    await page.getByRole("radio", { name: text(`demo.sector.${key}`) }).click();
    await expect(page.getByRole("radio", { name: text(`demo.sector.${key}`) })).toHaveAttribute(
      "aria-checked",
      "true",
    );
    await expect(page.getByText(text(offer.lead), { exact: true })).toBeVisible();
    for (const card of offer.highlights) {
      await expect(page.getByText(text(card.title), { exact: true })).toBeVisible();
      await expect(page.getByText(text(card.sub), { exact: true })).toBeVisible();
    }
    const list = page.getByRole("list", { name: text("demo.page.modules") });
    await expect(list.getByRole("listitem")).toHaveCount(offer.apps.length);
    await expect(list.getByRole("listitem").first()).toHaveText(text(offer.apps[0]!.name));
    for (const row of offer.apps) {
      await expect(list.getByText(text(row.name), { exact: true })).toHaveCount(1);
    }
    await expect(page.getByRole("button", { name: text(offer.button) }).first()).toBeVisible();
  }

  // Arrow keys move the kind. Retail follows manufacturing.
  await manufacturing.focus();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("radio", { name: text("demo.sector.retail") })).toHaveAttribute(
    "aria-checked",
    "true",
  );
  await expect(page.getByRole("button", { name: text("demo.action.open.retail") }).first()).toBeVisible();
  await page.keyboard.press("Home");
  await expect(manufacturing).toHaveAttribute("aria-checked", "true");

  await page.setViewportSize({ width: 390, height: 844 });
  for (const key of KINDS) {
    await page.getByRole("radio", { name: text(`demo.sector.${key}`) }).click();
    await expect(page.getByRole("button", { name: text(offerOf(offers, key).button) }).first()).toBeVisible();
  }
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
  ).toBeLessThanOrEqual(0);

  let settings = text("shell.settings");
  for (const language of ["en", "de"] as const) {
    const words = await say(page, language);
    await pickLanguage(page, language, settings);
    settings = words("shell.settings");
    await expect(page.getByRole("heading", { level: 1, name: words("demo.page.title") })).toBeVisible();
    await page.getByRole("radio", { name: words("demo.sector.cafe") }).click();
    await expect(page.getByText(words(offerOf(offers, "cafe").lead), { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: words("demo.action.open.cafe") }).first()).toBeVisible();
    const refused = language === "en" ? "coming soon" : "demnächst";
    await expect(page.getByText(refused, { exact: false })).toHaveCount(0);
  }

  await pickLanguage(page, "tr", settings);
  await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible();
  // A sticky header is painted over the middle of a full-page picture. The
  // page keeps it; the picture shows the document in order.
  await page.addStyleTag({ content: "header { position: static !important; }" });
  mkdirSync(SHOTS, { recursive: true });
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    for (const width of [1440, 390] as const) {
      await page.setViewportSize({ width, height: width === 1440 ? 900 : 844 });
      for (const offer of offers) {
        await page.getByRole("radio", { name: text(`demo.sector.${offer.key}`) }).click();
        await expect(page.getByText(text(offer.lead), { exact: true })).toBeVisible();
        const list = page.getByRole("list", { name: text("demo.page.modules") });
        await expect(list.getByRole("listitem")).toHaveCount(offer.apps.length);
        await expect(list.getByRole("listitem").first()).toHaveText(text(offer.apps[0]!.name));
        const gap = await spaceUnderRows(page, text("demo.page.modules"));
        expect(
          gap,
          `${offer.key} at ${width} ${scheme} leaves ${gap}px under its rows`,
        ).toBeLessThanOrEqual(48);
        await page.evaluate(() => document.fonts.ready);
        await page.screenshot({ path: join(SHOTS, `${offer.key}-${width}-${scheme}.png`), fullPage: true });
      }
    }
  }
});
