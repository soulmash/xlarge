import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Quality (spec 022). Every label comes from the dictionary the server sends.
// That a verdict is the tolerance's, a step is never skipped and a run keeps
// its items is proved in `quality`'s tests; here a person records a failing
// check and finds the nonconformity it opened, moves a complaint on, and
// completes a checklist run.

async function caller(page: Page, token: string) {
  return async (action: string, context: Record<string, unknown>) => {
    const response = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
    return response.json();
  };
}

test("a failing check opens a nonconformity", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const name = `pH of buffer ${unique()}`;
  await call("quality.add_point", { name, minValue: "6.5", maxValue: "7.5" });

  await openEntry(page, text("quality.nav.points"));
  await page.getByRole("row").filter({ hasText: name }).click();
  await page.getByRole("button", { name: text("quality.action.record_check"), exact: true }).click();
  const recording = page.getByRole("dialog");
  await recording.getByLabel(text("quality.field.value"), { exact: true }).fill("8.2");
  await recording.getByRole("button", { name: text("quality.action.record_check"), exact: true }).click();
  await expect(page.getByRole("row").filter({ hasText: /UYG-\d{4}-\d{4}/ })).toBeVisible();

  await openEntry(page, text("quality.nav.nonconformities"));
  const opened = page.getByRole("row").filter({ hasText: name });
  await expect(opened).toContainText(text("quality.source.check"));
  await opened.click();
  await page.getByRole("button", { name: text("quality.action.investigate"), exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(
    page.getByRole("definition").getByText(text("quality.nonconformity_state.investigating"), { exact: true }),
  ).toBeVisible();
  // turkish-on-purpose: these are the three button labels the enterprise slot would show, and this build must show none of them
  // The CAPA offer is an enterprise slot (spec 100). This build has the empty place and no button.
  await expect(page.getByRole("button", { name: "Open a CAPA", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "DÖF aç", exact: true })).toHaveCount(0);
  await expect(page.getByRole("button", { name: "CAPA öffnen", exact: true })).toHaveCount(0);
});

test("a complaint is received and moved on, and a checklist run is completed", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const call = await caller(page, token);
  const title = `Report late ${unique()}`;

  await openEntry(page, text("quality.nav.complaints"));
  await page.getByRole("button", { name: text("quality.action.receive_complaint"), exact: true }).click();
  const receiving = page.getByRole("dialog");
  // The partner dropdown and this box share the word. This is the one typed into.
  await receiving
    .getByRole("textbox", { name: text("quality.field.customer_name"), exact: true })
    .fill("A walk-in customer");
  await receiving.getByLabel(text("quality.field.title"), { exact: true }).fill(title);
  await receiving.getByRole("button", { name: text("quality.action.receive_complaint"), exact: true }).click();
  await expect(page.getByRole("heading", { name: title })).toBeVisible();
  await page.getByRole("button", { name: text("quality.action.advance_complaint"), exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(
    page.getByRole("definition").getByText(text("quality.complaint_state.in_review"), { exact: true }).first(),
  ).toBeVisible();

  const template = await call("quality.add_template", { name: `Weekly check ${unique()}` });
  await call("quality.add_item", { id: template.id, text: "Balance is level" });
  await openEntry(page, text("quality.nav.templates"));
  await page.getByRole("row").filter({ hasText: template.name }).click();
  await page.getByRole("button", { name: text("quality.action.start_run"), exact: true }).click();
  await page.getByRole("button", { name: text("quality.action.tick"), exact: true }).click();
  const ticking = page.getByRole("dialog");
  await ticking.getByLabel(text("quality.field.position"), { exact: true }).fill("1");
  await ticking.getByRole("button", { name: text("quality.action.tick"), exact: true }).click();
  await page.getByRole("button", { name: text("quality.action.complete_run"), exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(
    page.getByRole("definition").getByText(text("quality.run_state.completed"), { exact: true }),
  ).toBeVisible();
});
