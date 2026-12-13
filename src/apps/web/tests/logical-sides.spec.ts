import { expect, test } from "@playwright/test";
import { signIn } from "./session";

// Spec 210 question 6: the web client sides are logical. In Arabic, Hebrew,
// Persian and Urdu the shell mirrors, so the menu rail and the top bar first
// item move to the right edge. Only the direction changes; nothing else should.

test("the shell mirrors when the page direction is rtl", async ({ page }) => {
  const width = 1280;
  await page.setViewportSize({ width, height: 800 });
  await signIn(page);

  const rail = page.locator("#xl-menu-rail");
  const bar = page.locator("header").filter({ has: page.locator("#xl-account") });
  await expect(rail).toBeVisible();
  const first = bar.locator(":scope > *").locator("visible=true").first();
  await expect(first).toBeVisible();

  await page.evaluate(() => {
    document.documentElement.dir = "rtl";
  });
  await expect(page.locator("html")).toHaveAttribute("dir", "rtl");
  const railRight = await rail.boundingBox();
  const barRight = await bar.boundingBox();
  const firstRight = await first.boundingBox();
  expect(railRight, "the rail is drawn").not.toBeNull();
  expect(barRight, "the bar is drawn").not.toBeNull();
  expect(firstRight, "the bar first item is drawn").not.toBeNull();
  expect(railRight!.x, "the rail starts on the right").toBeGreaterThan(width / 2);
  expect(railRight!.x + railRight!.width, "the rail meets the right edge").toBeGreaterThan(width - 20);
  expect(firstRight!.x + firstRight!.width, "the bar first item ends on the right").toBeGreaterThan(width / 2);
  expect(barRight!.x + barRight!.width - (firstRight!.x + firstRight!.width), "the bar first item is at the bar end").toBeLessThan(40);

  await page.evaluate(() => {
    document.documentElement.dir = "ltr";
  });
  await expect(page.locator("html")).toHaveAttribute("dir", "ltr");
  const railLeft = await rail.boundingBox();
  const barLeft = await bar.boundingBox();
  const firstLeft = await first.boundingBox();
  expect(railLeft, "the rail is drawn").not.toBeNull();
  expect(barLeft, "the bar is drawn").not.toBeNull();
  expect(firstLeft, "the bar first item is drawn").not.toBeNull();
  expect(railLeft!.x, "the rail starts on the left").toBeLessThan(width / 2);
  expect(railLeft!.x, "the rail meets the left edge").toBeLessThan(20);
  expect(firstLeft!.x, "the bar first item starts on the left").toBeLessThan(width / 2);
  expect(firstLeft!.x - barLeft!.x, "the bar first item is at the bar start").toBeLessThan(40);
});
