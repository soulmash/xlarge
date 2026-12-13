import { expect, test, type Route } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// A search typed while a list's answer is still on its way must survive that
// answer and must be asked. The drawing stays on screen while the next read of
// the same list is in flight — a person who presses the entry again, or types
// as soon as the list appears, types into that drawing. The answer used to put
// a fresh search box on the screen with the words gone.
test("a search typed before a list's answer arrives is kept and searched", async ({ page }) => {
  test.setTimeout(90_000);
  await signIn(page);
  const text = await labels(page);
  await openEntry(page, text("identity.nav.people"));
  const box = page.getByPlaceholder(text("list.search"));
  await expect(box).toBeVisible();

  // The next read of this same list is held, so there is time to type into the
  // search box of the drawing that is still showing.
  let answer: Route | undefined;
  await page.route("**/api/v1/action", async (route) => {
    const data = route.request().postData() ?? "";
    if (data.includes('"name":"screen:identity.people"')) {
      answer = route;
      return;
    }
    await route.continue();
  });
  await openEntry(page, text("identity.nav.people"));
  await expect.poll(() => answer !== undefined, { message: "the list's answer was held" }).toBe(true);

  const typed = `search-${unique()}`;
  const asked = page.waitForRequest((request) => {
    const data = request.postData() ?? "";
    return data.includes('"name":"identity.list"') && data.includes(`"query":${JSON.stringify(typed)}`);
  });
  await box.fill(typed);
  expect(await box.inputValue(), "the words are in the box before the answer").toBe(typed);
  await answer!.continue();

  const request = await asked;
  expect(request.postData(), "the answer carries what was typed").toContain(typed);
  await expect(box, "the words are still in the box after the answer").toHaveValue(typed);
  // The search was answered, not just sent: nobody matches that address, so
  // the list is the empty state rather than the first page.
  await expect(page.getByText(text("list.empty"))).toBeVisible();
});

// A list already open carries what the person typed into it. Opening the same
// list from the palette with other words must show those words, not the older
// ones the surface kept, while a plain reread of the list still keeps what the
// person typed.
test("a list opened from the palette shows its words, and a plain reread keeps typing", async ({ page }) => {
  test.setTimeout(90_000);
  const token = await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const too = `Veli ${stamp}`;
  const made = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: {
      surfaceId: "",
      action: "employees.add_position",
      context: { code: `VELI${stamp}`, name: too, collar: "white" },
    },
  });
  expect(made.ok(), `employees.add_position: ${await made.text()}`).toBeTruthy();

  // A list on screen that the person has narrowed themselves. "ali" matches
  // the seeded Quality Manager and not the new position.
  await openEntry(page, text("employees.nav.positions"));
  await expect(page.getByRole("heading", { name: text("employees.title.positions") })).toBeVisible();
  const box = page.getByRole("searchbox", { name: text("list.search") });
  await box.fill("ali");
  await expect(page.getByRole("cell", { name: "Quality Manager", exact: true })).toBeVisible();

  // The palette finds the position on this list, whose rows lead nowhere of
  // their own, so choosing it opens the list narrowed to the words typed.
  await page.keyboard.press("ControlOrMeta+k");
  const palette = page.getByRole("dialog", { name: text("shell.palette") });
  await expect(palette).toBeVisible();
  await palette.getByPlaceholder(text("shell.palette")).fill(too);
  const found = palette
    .getByRole("option", { name: new RegExp(too) })
    .filter({ hasText: text("employees.nav.positions") });
  await expect(found).toBeVisible();
  await found.click();

  // The rows are the new search's, and the box says the words the list was
  // opened with rather than the old ones the surface was holding.
  await expect(page.getByRole("cell", { name: `VELI${stamp}`, exact: true })).toBeVisible();
  await expect(page.getByRole("cell", { name: "Quality Manager", exact: true })).toHaveCount(0);
  await expect(box, "the palette's words are in the box").toHaveValue(too);

  // The same list, opened from the palette again with the same words, is a new
  // open of it: the box says those words, not the ones typed after the first.
  // The screen and the about are the same as the drawing before it.
  await box.fill("ali");
  await expect(page.getByRole("cell", { name: "Quality Manager", exact: true })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+k");
  const again = page.getByRole("dialog", { name: text("shell.palette") });
  await expect(again).toBeVisible();
  await again.getByPlaceholder(text("shell.palette")).fill(too);
  const same = again
    .getByRole("option", { name: new RegExp(too) })
    .filter({ hasText: text("employees.nav.positions") });
  await expect(same).toBeVisible();
  await same.click();
  await expect(page.getByRole("cell", { name: `VELI${stamp}`, exact: true })).toBeVisible();
  await expect(box, "the palette's words replace the old typing").toHaveValue(too);

  // Opening the list from the menu is a fresh list, not the palette's search:
  // its box starts empty.
  const fresh = page.waitForResponse(
    (response) =>
      response.url().includes("/api/v1/action") &&
      (response.request().postData() ?? "").includes('"name":"screen:employees.positions"'),
  );
  await openEntry(page, text("employees.nav.positions"));
  await fresh;
  await expect(box, "a list opened from the menu starts empty").toHaveValue("");

  // A plain reread of a list keeps the person's own typing. Opened from the
  // menu again, the same screen and the same about is read once more, and the
  // words in the box are still the ones typed before it was asked for.
  await box.fill("ali");
  await expect(page.getByRole("cell", { name: "Quality Manager", exact: true })).toBeVisible();
  const reread = page.waitForResponse(
    (response) =>
      response.url().includes("/api/v1/action") &&
      (response.request().postData() ?? "").includes('"name":"screen:employees.positions"'),
  );
  await openEntry(page, text("employees.nav.positions"));
  await reread;
  await expect(box, "a plain reread keeps the person's typing").toHaveValue("ali");
  await expect(page.getByRole("cell", { name: "Quality Manager", exact: true })).toBeVisible();
  await expect(page.getByRole("cell", { name: `VELI${stamp}`, exact: true })).toHaveCount(0);
});
