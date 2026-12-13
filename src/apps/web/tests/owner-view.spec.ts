import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unfold, unique } from "./session";

// The owner looking without changing, and a module's note (spec 131), walked
// at a phone's width and a laptop's and photographed: the owner switches to
// looking from My account, the partners' list shows no way to add one and
// says how to switch back, and back the button is there again; a note on
// partners is at the top of its screens. Who sees a note and the writes
// refused at the door are `owner_view_walks.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  const entry = page.getByRole("button", { name: label, exact: true });
  // A phone's drawer, or at a desk its group's panel (spec 213).
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner looks without changing and a module's note is on its screens (${name})`, async ({ page }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

    // A note on partners, for everybody.
    const said = `Call new suppliers back within a day ${stamp}`;
    await menu(page, text("module_notes.nav.notes"));
    await expect(page.getByText(text("module_notes.text.list"))).toBeVisible();
    await press(page.getByRole("button", { name: text("module_notes.action.write"), exact: true }));
    const writing = page.getByRole("dialog");
    // A dropdown's label holds its options' words too, so it is found by a
    // part of its name.
    await writing.getByLabel(text("module_notes.field.module")).selectOption({ label: "partners" });
    await writing.getByLabel(text("module_notes.field.text"), { exact: true }).fill(said);
    await writing.getByRole("button", { name: text("module_notes.action.write"), exact: true }).click();
    await expect(page.getByRole("dialog")).toBeHidden();
    await menu(page, text("partners.nav.partners"));
    await expect(page.getByText(said)).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`note-${name}.png`), fullPage: true });

    // Looking without changing.
    await menu(page, text("auth.nav.account"));
    await press(page.getByRole("button", { name: text("auth.action.view_only"), exact: true }));
    await expect(page.getByText(text("auth.text.viewing_now"))).toBeVisible();
    await menu(page, text("partners.nav.partners"));
    // Wait for the partners screen itself: the account screen's own view-only
    // banner is the same words, so it would otherwise satisfy the next line
    // while the menu is still changing screens.
    await expect(page.getByText(said)).toBeVisible();
    await expect(page.getByText(text("shell.text.view_only"))).toBeVisible();
    await expect(page.getByRole("button", { name: text("partners.action.create"), exact: true })).toHaveCount(0);
    await fits();
    await page.screenshot({ path: test.info().outputPath(`view-only-${name}.png`), fullPage: true });

    // Back to changing, from the screen itself. The account screen already
    // offers this action of its own, and the door adds the same one at the top
    // of every screen (spec 131); the account screen stays mounted behind the
    // one being looked at, so take the visible button.
    await page
      .getByRole("button", { name: text("shell.action.change_again"), exact: true })
      .filter({ visible: true })
      .first()
      .click();
    await expect(page.getByText(text("shell.text.view_only"))).toBeHidden();
    await expect(await unfold(page.getByRole("button", { name: text("partners.action.create"), exact: true }))).toBeVisible();
    await fits();

    // The note taken away, so the next walk starts as this one did.
    await menu(page, text("module_notes.nav.notes"));
    await page.getByRole("cell", { name: said }).click();
    await press(page.getByRole("button", { name: text("module_notes.action.remove"), exact: true }));
    // Taking it away asks first.
    await page
      .getByRole("alertdialog")
      .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
      .click();
    await expect(page.getByText(text("module_notes.text.list"))).toBeVisible();
    await expect(page.getByRole("cell", { name: said })).toHaveCount(0);
  });
}
