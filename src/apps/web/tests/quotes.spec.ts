import { expect, test } from "@playwright/test";
import { labels, openEntry, signIn, unique, valueBeside } from "./session";

// A quote from start to finish (spec 013): started for a customer from the
// list's form, a line added on its own screen, what it comes to worked out,
// sent, and accepted by the customer.
//
// The expected text is never written here: every label comes from the
// dictionary the server sends.

test("a quote is written, sent and accepted", async ({ page }) => {
  const token = await signIn(page);
  const text = await labels(page);
  const customer = `Customer ${unique()}`;
  const made = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action: "partners.create", context: { name: customer } },
  });
  expect(made.ok(), await made.text()).toBeTruthy();

  await openEntry(page, text("sales.nav.quotes"));
  await expect(page.getByRole("heading", { name: text("sales.title.quotes") })).toBeVisible();
  await page.getByRole("button", { name: text("sales.action.create_quote"), exact: true }).click();
  await expect(page.getByRole("heading", { name: text("sales.title.new_quote") })).toBeVisible();
  // A long list of customers grows a search box and a "more" button beside
  // the dropdown, which join its name; the newest is on its first page.
  const partner = page.getByRole("combobox", { name: text("sales.field.partner") });
  await expect(partner).toBeVisible();
  await partner.selectOption({ label: customer });
  await page.getByRole("button", { name: text("action.save"), exact: true }).click();

  // The new quote's own screen, numbered and a draft.
  await expect(page.getByRole("heading", { name: /^TKF-\d{4}-\d{4}\b/ })).toBeVisible();
  await expect(page.getByRole("heading").getByText(text("sales.quote_state.draft"))).toBeVisible();

  // A line of words: two visits at a thousand, at 20 per cent VAT.
  await page.getByRole("button", { name: text("sales.action.add_text"), exact: true }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel(text("sales.field.description"), { exact: true }).fill("Sampling visit");
  await dialog.getByLabel(text("sales.field.qty"), { exact: true }).fill("2");
  await dialog.getByLabel(text("sales.field.unit_price"), { exact: true }).fill("1000");
  await dialog.getByRole("combobox", { name: text("sales.field.vat"), exact: true }).selectOption({ label: "KDV20" });
  await dialog.getByRole("button", { name: text("sales.action.add_text"), exact: true }).click();
  await expect(page.getByRole("cell", { name: "Sampling visit", exact: true })).toBeVisible();
  await expect(valueBeside(page, text("sales.field.gross"))).toHaveText(/2[.,]400/);

  // Sent: it is then as the customer received it.
  await page.getByRole("button", { name: text("sales.action.send"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("sales.quote_state.sent"))).toBeVisible();
  await expect(page.getByRole("button", { name: text("sales.action.add_text"), exact: true })).toHaveCount(0);

  // Accepted, after saying so.
  await page.getByRole("button", { name: text("sales.action.accept"), exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
  await expect(page.getByRole("heading").getByText(text("sales.quote_state.accepted"))).toBeVisible();
  const number = (await page.getByRole("heading", { name: /^TKF-\d{4}-\d{4}\b/ }).innerText()).split(/\s/)[0];

  // The quotes list says the year in figures.
  await openEntry(page, text("sales.nav.quotes"));
  await expect(page.getByText(text("sales.metric.win_rate"), { exact: true })).toBeVisible();
  await expect(page.getByText(text("sales.metric.won"), { exact: true })).toBeVisible();

  // And the customer's own screen lists the quote. The quotes list has the
  // same search and the customer's name, and a click there opens the quote,
  // so wait for the partners screen's own state in the page, not for a
  // heading that may be on its way out: its add button exists only there.
  await openEntry(page, text("partners.nav.partners"));
  const partners = page.getByRole("main");
  await expect(
    partners.getByRole("heading", { level: 1, name: text("partners.title.list"), exact: true }),
  ).toBeVisible();
  await expect(
    partners.getByRole("button", { name: text("partners.action.create"), exact: true }),
  ).toBeVisible();
  await partners.getByPlaceholder(text("list.search")).fill(customer);
  await expect(partners.getByRole("cell", { name: customer, exact: true })).toBeVisible();
  await partners.getByRole("cell", { name: customer, exact: true }).click();
  await expect(page.getByRole("heading", { name: customer })).toBeVisible();
  // The partner's quotes list opens as rows, its quoted numbers among them.
  const work = page.locator("section").filter({
    has: page.getByRole("heading", { name: text("partners.title.work"), exact: true }),
  });
  await expect(work).toBeVisible();
  await expect(work.getByRole("cell", { name: number, exact: true })).toBeVisible();
});
