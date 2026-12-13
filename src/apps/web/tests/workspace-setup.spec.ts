import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn } from "./session";

// The owner sets the workspace up (spec 081): the Modules screen lists every
// module with what it is for and whether it is on, and the card for what is
// still to come (empty since spec 128, when POS shipped); a module's screen
// offers switching it off where nothing needs it; a kind of business says
// what it would add and is applied; and the menu's groups are put in an order
// for everybody and put back. Walked at a phone's width and a laptop's, one
// after the other, since a workspace has one menu order, and photographed.
// Nothing is switched off here: every module these walks
// share is somebody else's walk at the same moment.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

async function yes(page: Page): Promise<void> {
  const text = await labels(page);
  await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
}

/** The next action the browser sends, by the name it carries. */
function sent(page: Page, action: string) {
  const name = `"name":"${action}"`;
  return page.waitForResponse(
    (response) =>
      response.url().endsWith("/api/v1/action") &&
      response.ok() &&
      (response.request().postData() ?? "").includes(name),
  );
}

/** Back opens the modules screen and the server reads it again (spec 078).
 *  The kinds of business are that screen: the heading alone can show and then
 *  be covered while a save that was still finishing draws its own next screen. */
async function backToModules(page: Page, text: (code: string) => string): Promise<void> {
  const shown = sent(page, "screen:workspace.modules");
  await page.goBack();
  await shown;
  await expect(
    page.getByRole("heading", { level: 1, name: text("workspace.title.modules"), exact: true }),
  ).toBeVisible();
  await expect(page.getByText(text("workspace.kind.cafe"), { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: text("workspace.action.menu") })).toBeVisible();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner sees the modules, a kind of business and the menu's order (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const say = (code: string, params: Record<string, string>) =>
      Object.entries(params).reduce((words, [key, value]) => words.replace(`{${key}}`, value), text(code));

    // Every module of this build is on. The card for what is still to come
    // stays, and its list is empty.
    await menu(page, text("workspace.nav.modules"));
    await expect(page.getByRole("heading", { level: 1, name: text("workspace.title.modules"), exact: true })).toBeVisible();
    await expect(page.getByText(text("feedback.module_about"))).toBeVisible();
    await expect(
      page
        .getByRole("row")
        .filter({ has: page.getByRole("button", { name: text("pos.module_name"), exact: true }) })
        .getByText(text("workspace.state.on"), { exact: true }),
    ).toBeVisible();
    // A module whose manifest says it is beta wears the mark; a stable one
    // has nothing beside its name.
    const beta = text("module.stage.beta");
    const rowOf = (name: string) =>
      page.getByRole("row").filter({ has: page.getByRole("button", { name, exact: true }) });
    await expect(rowOf(text("payroll.module_name")).getByText(beta, { exact: true })).toBeVisible();
    await expect(rowOf(text("partners.module_name")).getByText(beta, { exact: true })).toHaveCount(0);
    const coming = page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name: text("workspace.title.coming"), exact: true }) })
      .last();
    await expect(coming.getByRole("heading", { name: text("workspace.title.coming"), exact: true })).toBeVisible();
    await expect(coming.getByText(text("list.empty"), { exact: true })).toBeVisible();
    // This workspace has every module on: nothing to turn on.
    await expect(page.getByRole("button", { name: text("workspace.action.everything_on") })).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`modules-${name}.png`), fullPage: true });

    // One module with nothing on needing it, so the owner's switch shows:
    // feedback depends on nothing, and nothing depends on it.
    await page.getByText(text("feedback.module_about")).click();
    await expect(page.getByRole("heading", { level: 1, name: text("workspace.title.module"), exact: true })).toBeVisible();
    await expect(
      page
        .getByRole("definition")
        .filter({ hasText: new RegExp(`^${text("feedback.module_name")}$`) }),
    ).toBeVisible();
    await expect(
      page
        .getByRole("definition")
        .filter({ hasText: new RegExp(`^${text("workspace.state.on")}$`) }),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: text("workspace.action.switch_off"), exact: true })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`module-${name}.png`), fullPage: true });

    // A kind of business: what it would add here. POS is already on.
    await backToModules(page, text);
    await page.getByText(text("workspace.kind.cafe"), { exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: text("workspace.title.preset"), exact: true })).toBeVisible();
    await expect(page.getByText(text("workspace.preset_state.on")).first()).toBeVisible();
    await expect(
      page
        .getByRole("row")
        .filter({ has: page.getByRole("button", { name: text("pos.module_name"), exact: true }) })
        .getByText(text("workspace.preset_state.on"), { exact: true }),
    ).toBeVisible();
    // Applying reads the kind again. Back before that read finishes is painted
    // over by it: the modules heading never stays, which is the phone walk's
    // flake under a busy server.
    await page.getByRole("button", { name: text("workspace.action.apply") }).click();
    const applied = sent(page, "workspace.apply");
    const redrawn = sent(page, "screen:workspace.preset");
    await yes(page);
    await applied;
    await redrawn;
    await expect(page.getByRole("heading", { level: 1, name: text("workspace.title.preset"), exact: true })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`kind-${name}.png`), fullPage: true });

    // The menu's order: the commercial group to the top, kept, and put back.
    await backToModules(page, text);
    await page.getByRole("button", { name: text("workspace.action.menu") }).click();
    await expect(page.getByRole("heading", { level: 1, name: text("workspace.title.menu"), exact: true })).toBeVisible();
    const groups = page.locator("li[data-kind]");
    const commercial = text("shell.group.commercial");
    const up = page.getByRole("button", { name: say("arrange.move_up", { name: commercial }) });
    while (await up.isEnabled()) await up.click();
    await expect(groups.first()).toHaveAttribute("data-kind", "commercial");
    // A group's screens, unfolded: moved, never hidden, so no box to untick.
    const inside = new RegExp(text("arrange.inside").replace("{count}", "\\d+"));
    await groups.first().getByRole("button", { name: inside }).click();
    await expect(groups.first().getByText(text("sales.nav.quotes"), { exact: true })).toBeVisible();
    await expect(page.getByRole("checkbox")).toHaveCount(0);
    await page.getByRole("button", { name: text("action.save"), exact: true }).click();
    await expect(groups.first()).toHaveAttribute("data-kind", "commercial");
    await expect(page.getByText(text("arrange.unsaved"))).toHaveCount(0);
    await page.screenshot({ path: test.info().outputPath(`menu-${name}.png`), fullPage: true });

    await page.getByRole("button", { name: text("arrange.reset"), exact: true }).click();
    await yes(page);
    await expect(groups.first()).toHaveAttribute("data-kind", "daily_work");
  });
}
