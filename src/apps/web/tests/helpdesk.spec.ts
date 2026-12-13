import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, press, signIn, unique } from "./session";

// The helpdesk (spec 121), walked at a phone's width and a laptop's and
// photographed: a customer asks for help from the portal; the staff answer it
// and write an internal note; the customer sees the answer and not the note.
// An article drafted and published, found by a word in capitals. Reopening,
// another customer refused and two workspaces are `helpdesk/tests/rules.rs`.

test.describe.configure({ mode: "serial" });

async function menu(page: Page, label: string): Promise<void> {
  await openEntry(page, label);
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a customer's request answered, the note kept back, an article found (${name})`, async ({
    page,
    browser,
  }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async (on: Page) =>
      expect(await on.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const call = async (action: string, context: Record<string, unknown>) => {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
      return response.json();
    };
    const partner = await call("partners.create", { name: `Helped ${stamp}`, kind: "customer" });
    const issued = await call("customer_portal.issue", { partner: partner.id });

    // The customer asks for help through their link.
    const stranger = await browser.newContext({ viewport: { width, height } });
    const customer = await stranger.newPage();
    await customer.goto(issued.secretLink);
    await expect(customer.getByRole("heading", { name: text("customer_portal.title.home") })).toBeVisible({
      timeout: 15_000,
    });
    await menu(customer, text("helpdesk.nav.portal_tickets"));
    await customer.getByRole("button", { name: text("helpdesk.action.portal_open"), exact: true }).click();
    const asking = customer.getByRole("dialog");
    const title = `Pump ${stamp}`;
    await asking.getByLabel(text("helpdesk.field.subject"), { exact: true }).fill(title);
    await asking.getByLabel(text("helpdesk.field.body"), { exact: true }).fill("It stops after a minute.");
    await asking.getByRole("button", { name: text("helpdesk.action.portal_open"), exact: true }).click();
    await expect(customer.getByRole("cell", { name: "It stops after a minute.", exact: true })).toBeVisible();

    // The staff answer it, and write a note of their own.
    await menu(page, text("helpdesk.nav.tickets"));
    await page.getByPlaceholder(text("list.search")).fill(title);
    await page.getByRole("cell", { name: title, exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("helpdesk.state.open"))).toBeVisible();
    const write = async (body: string, internal: boolean) => {
      await press(page.getByRole("button", { name: text("helpdesk.action.reply"), exact: true }));
      const replying = page.getByRole("dialog");
      await replying.getByLabel(text("helpdesk.field.body"), { exact: true }).fill(body);
      if (internal) await replying.getByLabel(text("helpdesk.field.internal"), { exact: true }).check();
      await replying.getByRole("button", { name: text("helpdesk.action.reply"), exact: true }).click();
      await expect(page.getByRole("cell", { name: body, exact: true })).toBeVisible();
    };
    await write("We will call you this afternoon.", false);
    await write("Their contract ends in March.", true);
    await fits(page);
    await page.screenshot({ path: test.info().outputPath(`ticket-${name}.png`), fullPage: true });

    // The customer sees the answer and not the note.
    await customer.reload();
    await expect(customer.getByRole("heading").first()).toBeVisible({ timeout: 15_000 });
    await menu(customer, text("helpdesk.nav.portal_tickets"));
    await customer.getByRole("cell", { name: title, exact: true }).click();
    await expect(customer.getByRole("cell", { name: "We will call you this afternoon.", exact: true })).toBeVisible();
    await expect(customer.getByText("Their contract ends in March.")).toHaveCount(0);
    await fits(customer);
    await customer.screenshot({ path: test.info().outputPath(`portal-${name}.png`), fullPage: true });
    await stranger.close();

    // An article drafted, published and found by a word in capitals.
    await menu(page, text("helpdesk.nav.articles"));
    await press(page.getByRole("button", { name: text("helpdesk.action.write_article"), exact: true }));
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("helpdesk.field.title"), { exact: true }).fill(`Restarting ${stamp}`);
    await writing.getByLabel(text("helpdesk.field.article_body"), { exact: true }).fill("Turn the pump off and on.");
    await writing.getByRole("button", { name: text("helpdesk.action.write_article"), exact: true }).click();
    await expect(page.getByRole("heading", { name: `Restarting ${stamp}` })).toBeVisible();
    await press(page.getByRole("button", { name: text("helpdesk.action.publish"), exact: true }));
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByText("Turn the pump off and on.").first()).toBeVisible();
    await menu(page, text("helpdesk.nav.articles"));
    await page.getByLabel(text("helpdesk.field.words"), { exact: true }).fill(`RESTARTING ${stamp}`);
    await page.getByRole("main").getByRole("button", { name: text("helpdesk.action.search"), exact: true }).click();
    await expect(page.getByRole("cell", { name: `Restarting ${stamp}`, exact: true })).toBeVisible();
    await fits(page);
  });
}
