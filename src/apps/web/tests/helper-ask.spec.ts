import { expect, test, type Page } from "@playwright/test";
import { labels, signIn } from "./session";

// YerlyBot answering in words (spec 036), where the workspace has a model:
// the owner points it at the walks' model in the building, and a question is
// answered from the help articles, naming the one it used, which opens. The
// model is sent the question and the articles alone; that it is never sent a
// row is the platform's test. Walked at a phone's width and a laptop's.

async function act(page: Page, token: string, action: string, context: Record<string, unknown>) {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
  return response.json();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`YerlyBot answers from the articles (${name})`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    // The walks share one workspace: the model is registered by whichever
    // walk comes first, and the others find it there.
    const shown = await act(page, token, "agents.model", {});
    if (!shown.model) {
      await act(page, token, "agents.set_model", {
        place: "local",
        endpoint: "walk-model",
        model: "walk-model",
      });
    }

    await page.getByRole("button", { name: text("helper.open"), exact: true }).click();
    const bubble = page.getByRole("dialog", { name: text("helper.title") });
    // turkish-on-purpose: a Turkish question, answered from the Turkish article
    await bubble.getByRole("textbox", { name: text("helper.ask") }).fill("faturayı nasıl keserim");
    await bubble.getByRole("button", { name: text("agents.action.ask"), exact: true }).click();
    const said = bubble.getByRole("status");
    await expect(said).toContainText("Fatura kesmek");
    await expect(said).not.toContainText("[invoice.issue]");
    await expect(said.getByText(text("helper.used"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`helper-ask-${name}.png`) });
    await said.getByRole("button", { name: "Fatura kesmek" }).click();
    await expect(bubble.getByRole("heading", { name: "Fatura kesmek" })).toBeVisible();
  });
}
