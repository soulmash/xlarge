import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, openEntry, signIn, unique } from "./session";

// Inspection bodies (spec 158), walked at a phone's width and a laptop's:
// an inspection given to the person signed in, opened from My inspections
// today, started, ticked, completed and issued with a finite retention policy.
// Refusals, the photo, holds and expiry are `inspection/tests/rules.rs`.

test.describe.configure({ mode: "serial" });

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

/** Today where the workspace is, as a day box sends it. */
function today(): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: "Europe/Istanbul" }).format(new Date());
}

type Answer = {
  id?: string;
  version?: number;
  rows?: { id: string; email?: string; userEmail?: string; version?: number }[];
};

/** The signed-in person's staff card. The second width finds the card the first linked. */
async function inspector(
  call: (action: string, context: Record<string, unknown>) => Promise<Answer>,
): Promise<string> {
  const staff = (await call("employees.list", { limit: 200 })).rows ?? [];
  const existing = staff.find((card) => card.userEmail === DEVELOPER_EMAIL);
  if (existing) return existing.id;
  const account = (await call("identity.list", { limit: 200 })).rows?.find(
    (person) => person.email === DEVELOPER_EMAIL,
  );
  if (!account) throw new Error("the developer has no account");
  const made = await call("employees.create", { name: "Dev Inspector" });
  if (!made.id || made.version === undefined) throw new Error("the card was not made");
  await call("employees.link_user", { id: made.id, version: made.version, user: account.id });
  return made.id;
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`an inspector completes and issues today's inspection with retention (${name})`, async ({
    page,
  }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const token = await signIn(page);
    const text = await labels(page);
    const call = await caller(page, token);
    const mark = unique();
    const item = `crane ${mark}`;
    const region = await call("inspection.add_region", { name: `Marmara ${mark}` });
    const scheme = await call("inspection.add_scheme", { name: `Lifting ${mark}` });
    const checklist = await call("inspection.add_template", { name: `Pressure ${mark}` });
    await call("inspection.add_item", { template: checklist.id, text: "The hook", required: true });
    const person = await inspector(call);
    await call("inspection.authorise", {
      employee: person,
      scheme: scheme.id,
      regions: region.id,
    });
    const partner = await call("partners.create", { name: `Deniz ${mark}`, kind: "customer" });
    await call("inspection.plan", {
      partner: partner.id,
      item,
      region: region.id,
      scheme: scheme.id,
      template: checklist.id,
      inspector: person,
      plannedOn: today(),
    });

    await openEntry(page, text("inspection.nav.today"));
    await expect(
      page.getByRole("heading", { level: 1, name: text("inspection.title.today"), exact: true }),
    ).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(
      true,
    );
    await page.screenshot({ path: test.info().outputPath(`inspection-today-${name}.png`), fullPage: true });
    await page.getByRole("row").filter({ hasText: item }).click();

    await expect(page.getByRole("heading", { level: 1, name: /INS-\d{4}-\d{4}/ })).toBeVisible();
    await page.getByRole("button", { name: text("inspection.action.start"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("inspection.state.in_progress"))).toBeVisible();

    await page.getByRole("button", { name: text("inspection.action.tick"), exact: true }).click();
    const ticking = page.getByRole("dialog");
    await ticking.getByLabel(text("inspection.field.position"), { exact: true }).fill("1");
    await ticking
      .getByLabel(text("inspection.field.verdict"), { exact: true })
      .selectOption("in_order");
    await ticking.getByRole("button", { name: text("inspection.action.tick"), exact: true }).click();
    await expect(page.getByRole("row").filter({ hasText: text("inspection.verdict.in_order") })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(
      true,
    );

    await page.getByRole("button", { name: text("inspection.action.complete"), exact: true }).click();
    await page.getByRole("button", { name: text("action.yes_go_ahead"), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("inspection.state.done"))).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`inspection-one-${name}.png`), fullPage: true });

    await page.getByRole("button", { name: text("inspection.action.conclude"), exact: true }).click();
    const conclusion = page.getByRole("dialog");
    await conclusion
      .getByLabel(text("inspection.field.conclusion"), { exact: true })
      .fill("Fit for use.");
    await conclusion
      .getByRole("button", { name: text("inspection.action.conclude"), exact: true })
      .click();

    await page.getByRole("button", { name: text("inspection.action.issue"), exact: true }).click();
    const issuing = page.getByRole("dialog");
    await issuing
      .getByLabel(text("inspection.field.purpose"), { exact: true })
      .fill("Customer equipment safety");
    await issuing
      .getByLabel(text("inspection.field.retention_until"), { exact: true })
      .fill(new Date(Date.now() + 86_400_000).toISOString().slice(0, 16));
    await issuing.getByRole("button", { name: text("inspection.action.issue"), exact: true }).click();
    const report = page.getByRole("row").filter({ hasText: "Customer equipment safety" });
    await expect(report).toBeVisible();
    await report.click();
    await expect(page.getByRole("heading", { level: 1, name: /INS-\d{4}-\d{4}/ })).toBeVisible();
    await expect(page.getByLabel(text("inspection.field.purpose"), { exact: true })).toHaveValue(
      "Customer equipment safety",
    );
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(
      true,
    );
    await page.screenshot({ path: test.info().outputPath(`inspection-retention-${name}.png`), fullPage: true });
  });
}
