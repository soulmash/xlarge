import { expect, test } from "@playwright/test";
import { labels, revealEntry, signIn } from "./session";

// YerlyBot with the server setting off (spec 036). The bubble is not drawn,
// and the server answers none of the requests the bubble sends. Walked at a
// phone's width and a laptop's, and photographed. This server is not the one
// `just e2e` starts: that one is started with the helper on.

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`with the server setting off, no bubble is drawn (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);

    const entry = page.getByRole("button", { name: text("identity.nav.people"), exact: true });
    if (!(await entry.isVisible())) await revealEntry(page, entry, text("identity.nav.people"));
    await entry.click();
    await expect(page.getByRole("heading", { name: text("identity.title.people") }).first()).toBeVisible();

    await expect(page.locator("[data-tour=bubble]")).toHaveCount(0);
    await expect(page.getByRole("button", { name: text("helper.open"), exact: true })).toHaveCount(0);
    await expect(page.getByRole("dialog", { name: text("helper.title") })).toHaveCount(0);
    // No bubble, so no band under the page. The page's own padding is the
    // same on the bottom as on the top.
    const padding = await page.evaluate(() => {
      const main = document.querySelector("main");
      const shell = main?.parentElement;
      if (!main || !shell) return null;
      const pageStyle = getComputedStyle(main);
      return {
        shell: getComputedStyle(shell).paddingBottom,
        bottom: pageStyle.paddingBottom,
        top: pageStyle.paddingTop,
      };
    });
    expect(padding).not.toBeNull();
    expect(padding!.shell).toBe("0px");
    expect(padding!.bottom).toBe(padding!.top);
    await page.screenshot({ path: test.info().outputPath(`helper-off-${name}.png`) });

    for (const [action, context] of [
      ["help.home", { screen: "identity.people" }],
      ["help.search", { query: "fatura" }],
      ["help.article", { id: "platform.start" }],
      ["help.ask", { query: "fatura" }],
      ["support.threads", {}],
      ["support.thread", { id: "x" }],
      ["support.write", { text: "Hello" }],
    ] as const) {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.status(), action).toBe(404);
      expect(((await response.json()) as { code?: string }).code, action).toBe("helper.closed");
    }
  });
}
