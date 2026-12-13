import { expect, test } from "@playwright/test";
import { atTheEndClearOfTheBubble } from "./bubble";
import { labels, openEntry, signIn, unique } from "./session";

// The bubble sits over the corner of every screen (spec 036). Scrolled to
// the end, a long list last row and a long form last button stay fully
// in view and clear of the button, at a phone width and a laptop width. The
// shell keeps a band under the page for the bubble, and only while it is
// drawn.

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the last row and the last button stay clear of the bubble (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = (action: string, context: Record<string, unknown>) =>
      page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });

    const marker = `Clear ${unique()}`;
    for (let i = 0; i < 30; i++) {
      const made = await call("partners.create", { name: `${marker} ${i}`, kind: "customer" });
      expect(made.ok(), await made.text()).toBeTruthy();
    }

    await openEntry(page, text("partners.nav.partners"));
    const table = page.getByRole("table");
    await expect.poll(async () => table.getByRole("row").count()).toBeGreaterThan(20);
    await atTheEndClearOfTheBubble(page, table.getByRole("row").last());

    await page.getByRole("button", { name: text("partners.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { name: text("partners.title.new"), exact: true })).toBeVisible();
    const save = page.locator("main form").getByRole("button", { name: text("action.save"), exact: true });
    await atTheEndClearOfTheBubble(page, save);

    // The band is the bubble own height: the button, the gap under it, and
    // the safe area. Measured from the button on the screen, not from a guess.
    const bubble = await page.locator("[data-tour=bubble]").boundingBox();
    const view = page.viewportSize();
    const band = await page.evaluate(() => {
      const main = document.querySelector("main");
      const shell = main?.parentElement;
      return shell ? parseFloat(getComputedStyle(shell).paddingBottom) : 0;
    });
    expect(bubble).not.toBeNull();
    expect(view).not.toBeNull();
    expect(band).toBeGreaterThanOrEqual(view!.height - bubble!.y - 1);
  });
}
