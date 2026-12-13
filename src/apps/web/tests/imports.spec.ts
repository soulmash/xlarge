import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// Loading a spreadsheet, the way a person does it.
//
// Until this screen existed the only way into a workspace's first thousand
// partners was a command line, which is not a thing the person who has the
// spreadsheet has. What the walk proves is the whole of it: the file goes up,
// the product says what it makes of it **before** anything is written, the
// rows go in when somebody presses the button, and the one row it refused is
// listed with the reason on the box it concerns.

test("a spreadsheet is checked, its refused row is shown, and the rest go in", async ({ page }) => {
  test.setTimeout(90_000);
  await signIn(page);
  const text = await labels(page);

  await openEntry(page, text("imports.nav.imports"));
  await expect(page.getByRole("heading", { name: text("imports.title.jobs") })).toBeVisible();
  await page.getByRole("button", { name: text("imports.action.new") }).click();

  // What the file holds: the form the rows are saved through, read from the
  // dictionary rather than shown as `partners.title.form`.
  await page
    .getByLabel(text("imports.field.target"))
    .selectOption({ label: text("partners.title.new") });

  // Two partners and one row with no name, which is the one the check refuses.
  // A file on disk rather than one built here: these tests are typechecked
  // without Node's own types, so there is no `Buffer` to make one with, and a
  // fixture a person can open is easier to read than a string with newlines in
  // it anyway.
  const first = "Acme Kimya";
  const second = "Globex Laboratuvar";
  await page.getByLabel(text("imports.field.file"), { exact: true }).setInputFiles("tests/fixtures/partners.csv");
  await page.getByRole("button", { name: text("imports.action.check") }).click();

  // Nothing is loaded yet: the job is on the list with two rows waiting and one
  // already refused.
  await expect(page.getByRole("cell", { name: "partners.csv" }).first()).toBeVisible();
  await page.getByRole("cell", { name: "partners.csv" }).first().click();

  // The refused row, by the number the spreadsheet shows beside it and the
  // reason on the box it concerns.
  await expect(page.getByRole("cell", { name: text("field.required"), exact: true })).toBeVisible();
  await expect(page.getByRole("cell", { name: "3", exact: true })).toBeVisible();

  // And the rows go in when somebody presses the button, not before.
  await page.getByRole("button", { name: text("imports.action.load") }).click();
  await expect(page.getByRole("heading", { name: text("imports.title.jobs") })).toBeVisible();

  await openEntry(page, text("partners.nav.partners"));
  await expect(page.getByRole("cell", { name: first }).first()).toBeVisible();
  await expect(page.getByRole("cell", { name: second }).first()).toBeVisible();
});

test("a load that is given up writes nothing", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);

  await openEntry(page, text("imports.nav.imports"));
  await page.getByRole("button", { name: text("imports.action.new") }).click();
  await page
    .getByLabel(text("imports.field.target"))
    .selectOption({ label: text("partners.title.new") });
  await page
    .getByLabel(text("imports.field.file"), { exact: true })
    .setInputFiles("tests/fixtures/one-partner.csv");
  await page.getByRole("button", { name: text("imports.action.check") }).click();

  // The check wrote a job and nothing else. Giving it up acts on that job
  // without naming it: the screen was opened about it, from its row.
  await page.getByRole("cell", { name: "one-partner.csv" }).first().click();
  await page.getByRole("button", { name: text("imports.action.give_up") }).click();
  await expect(page.getByRole("heading", { name: text("imports.title.jobs") })).toBeVisible();

  // And the partner in that file was never made.
  await openEntry(page, text("partners.nav.partners"));
  await expect(page.getByRole("heading", { name: text("partners.title.list") })).toBeVisible();
  await expect(page.getByRole("cell", { name: "Vazgecilen Kimya" })).toHaveCount(0);
});

test("rows pasted from a spreadsheet are loaded, and the history finds them", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const name = `Pasted ${unique()}`;

  await openEntry(page, text("imports.nav.imports"));
  // Pasted on a screen of their own, beside the one for a file (spec 010).
  await page.getByRole("button", { name: text("imports.action.paste") }).click();
  await page
    .getByLabel(text("imports.field.target"))
    .selectOption({ label: text("partners.title.new") });
  // What a spreadsheet puts on the clipboard: tabs between the cells.
  await page.getByLabel(text("imports.field.rows")).fill(`name\tkind\n${name}\tcustomer`);
  await page.getByRole("button", { name: text("imports.action.check") }).click();
  await expect(page.getByRole("heading", { name: text("imports.title.jobs") })).toBeVisible();

  // The history is searched like every other list (spec 010): the pasted rows
  // were kept under a name of their own.
  await page.getByRole("searchbox", { name: text("list.search") }).fill("pasted");
  const job = page.getByRole("cell", { name: /^pasted-/ }).first();
  await expect(job).toBeVisible();
  await job.click();
  await page.getByRole("button", { name: text("imports.action.load") }).click();
  await expect(page.getByRole("heading", { name: text("imports.title.jobs") })).toBeVisible();

  await openEntry(page, text("partners.nav.partners"));
  await page.getByRole("searchbox", { name: text("list.search") }).fill(name);
  await expect(page.getByRole("cell", { name, exact: true })).toBeVisible();
});
