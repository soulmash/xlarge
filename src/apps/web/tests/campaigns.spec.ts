import { expect, test, type Page } from "@playwright/test";
import { labels, press, revealEntry, signIn, unfold, unique } from "./session";

// Campaigns (spec 123), walked at a phone's width and a laptop's and
// photographed: a consent recorded, a campaign written, its recipients added
// (one consented, one not), a lead it brought named and its return read, and
// the campaign scheduled while sending is still off. Sending, the share of the
// day, the withdrawal link and two workspaces are `campaigns/tests/rules.rs`,
// `campaign_walks.rs` and `just rehearse campaigns`.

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
  test(`a campaign written, given its recipients and scheduled (${name})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const stamp = unique();
    const fits = async () =>
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    const call = async (action: string, context: Record<string, unknown>) => {
      const response = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${token}` },
        data: { surfaceId: "", action, context },
      });
      expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
      return response.json();
    };
    const reader = `reader-${stamp}@example.com`.toLowerCase();
    // The lead the campaign will be named as bringing, there before its
    // screen opens.
    const lead = `Lead ${stamp}`;
    await call("crm.create", { title: lead, worth: "300" });
    const stranger = `stranger-${stamp}@example.com`.toLowerCase();

    // A consent, recorded with its day and how.
    await menu(page, text("campaigns.nav.consents"));
    await press(page.getByRole("button", { name: text("campaigns.action.record_consent"), exact: true }));
    const recording = page.getByRole("dialog");
    await recording.getByLabel(text("campaigns.field.address"), { exact: true }).fill(reader);
    await recording.getByLabel(text("campaigns.field.given_on"), { exact: true }).fill("2026-10-01");
    await recording.getByLabel(text("campaigns.field.how"), { exact: true }).fill("Ticked on the order form");
    await recording.getByRole("button", { name: text("campaigns.action.record_consent"), exact: true }).click();
    await page.getByPlaceholder(text("list.search")).fill(reader);
    await expect(page.getByRole("cell", { name: reader, exact: true })).toBeVisible();
    const consentRows = await call("campaigns.consents", { query: reader });
    expect(Object.keys(consentRows.rows[0]).sort()).toEqual(["address", "givenOn", "how", "withdrawnOn"]);
    await fits();

    // A campaign, written; its recipients added.
    const title = `Autumn ${stamp}`;
    await menu(page, text("campaigns.nav.campaigns"));
    await press(page.getByRole("button", { name: text("campaigns.action.create"), exact: true }));
    const writing = page.getByRole("dialog");
    await writing.getByLabel(text("campaigns.field.title"), { exact: true }).fill(title);
    await writing.getByLabel(text("campaigns.field.subject"), { exact: true }).fill("Our new prices");
    await writing.getByLabel(text("campaigns.field.body"), { exact: true }).fill("Our new prices are out.");
    await writing.getByLabel(text("campaigns.field.cost"), { exact: true }).fill("100");
    await writing.getByLabel(text("campaigns.field.purpose"), { exact: true }).fill("Product news");
    await writing.getByLabel(text("campaigns.field.retention_until"), { exact: true }).fill("2030-01-15T09:00");
    await writing.getByRole("button", { name: text("campaigns.action.create"), exact: true }).click();
    await expect(page.getByRole("heading", { name: title })).toBeVisible();
    await expect(page.getByText(text("campaigns.text.sending_off"))).toBeVisible();
    await press(page.getByRole("button", { name: text("campaigns.action.add_recipients"), exact: true }));
    const adding = page.getByRole("dialog");
    await adding.getByLabel(text("campaigns.field.addresses"), { exact: true }).fill(`${reader}\n${stranger}`);
    await adding.getByRole("button", { name: text("campaigns.action.add_recipients"), exact: true }).click();
    await expect(page.getByRole("cell", { name: reader, exact: true })).toBeVisible();
    await expect(page.getByRole("cell", { name: stranger, exact: true })).toBeVisible();
    await fits();

    // A lead it brought: worth 300 against a cost of 100, a return of 2.
    await press(page.getByRole("button", { name: text("campaigns.action.brought_lead"), exact: true }));
    const naming = page.getByRole("dialog");
    await naming
      .getByRole("combobox", { name: text("campaigns.field.lead"), exact: true })
      .selectOption({ label: lead });
    await naming.getByRole("button", { name: text("campaigns.action.brought_lead"), exact: true }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    const listed = await call("campaigns.list", { query: title });
    const shown = await call("campaigns.get", { id: listed.rows[0].id });
    expect([Number(shown.value), Number(shown.roi), shown.brought]).toEqual([300, 2, 1]);
    expect(Object.keys(shown.items[0]).sort()).toEqual(["address", "name", "reason", "state"]);
    expect(shown.readers).toBe("campaigns.read");

    // Scheduled; nothing goes while sending is off.
    await press(page.getByRole("button", { name: text("campaigns.action.schedule"), exact: true }));
    const scheduling = page.getByRole("dialog");
    await scheduling.getByLabel(text("campaigns.field.send_at"), { exact: true }).fill("2030-01-15T09:00");
    await scheduling.getByRole("button", { name: text("campaigns.action.schedule"), exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByText(text("campaigns.state.scheduled"), { exact: true }).first()).toBeVisible();
    await expect(await unfold(page.getByRole("button", { name: text("campaigns.action.unschedule"), exact: true }))).toBeVisible();
    await fits();
    await page.screenshot({ path: test.info().outputPath(`campaign-${name}.png`), fullPage: true });
  });
}
