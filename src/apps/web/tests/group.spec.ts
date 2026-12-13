import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unfold } from "./session";

// A group of workspaces (spec 083), walked at a phone's width and a laptop's
// and photographed: made with this workspace at its head, its members and its
// figures for a period with their total, an ask for a workspace this server
// does not have refused in words, and the group ended. This suite's server has
// one workspace; joining from another is the server's walk
// (`group_walks.rs`) and `just rehearse group`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner makes a group, reads its figures and ends it (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const yes = () => page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();

    await menu(page, text("workspace.nav.group"));
    const title = page.getByRole("heading", { level: 1, name: text("workspace.title.group"), exact: true });
    await expect(title).toBeVisible();
    await page.getByLabel(text("workspace.field.group_name"), { exact: true }).fill("Holding");
    await press(page.getByRole("button", { name: text("workspace.action.group_form") }));
    await yes();
    await expect(page.getByRole("cell", { name: text("workspace.group_state.head") })).toBeVisible();

    // A workspace this server does not have is refused in words.
    await page.getByLabel(text("workspace.field.group_address"), { exact: true }).fill("nowhere");
    await press(page.getByRole("button", { name: text("workspace.action.group_ask") }));
    await yes();
    await expect(page.getByText(text("group.no_such_workspace"))).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await page.screenshot({ path: test.info().outputPath(`group-${name}.png`), fullPage: true });

    // The figures for the period, member by member and together.
    await press(page.getByRole("button", { name: text("workspace.action.group_figures") }));
    await expect(
      page.getByRole("heading", { level: 1, name: text("workspace.title.group_figures"), exact: true }),
    ).toBeVisible();
    await expect(page.getByText(text("workspace.text.group_figures"))).toBeVisible();
    await expect(page.getByRole("heading", { name: text("workspace.title.group_total") })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`group-figures-${name}.png`), fullPage: true });

    // Ended: none again, for the next walk.
    await page.goBack();
    await expect(title).toBeVisible();
    await press(page.getByRole("button", { name: text("workspace.action.group_end") }));
    await yes();
    await expect(await unfold(page.getByRole("button", { name: text("workspace.action.group_form") }))).toBeVisible();
  });
}
