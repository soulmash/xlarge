import { expect, test, type Page } from "@playwright/test";
import { doorOffers, frontDoor, labels, openEntry, signIn } from "../tests/session";

// Pictures of the core's screens, light and dark, for whoever has to judge
// how the product looks (spec 007). Not a test of anything: `just
// screenshots <label>` runs it, and the pictures land in
// target/screenshots/<label>/ to be put beside another set.
//
// The laboratory's day (samples, the worklist, results) left the core in
// spec 207 step 2.6, and its walk went with it to xlarge-lims (spec 213,
// 1D.3): what is here draws in the core alone.
//
// The data is made here, through the same actions a screen sends, with names
// a laboratory would use. The walks in tests/ stamp every name with a number
// so that walks running side by side never meet, which is right for a test and
// makes a picture nobody can judge.


type Row = { id: string; code?: string; [key: string]: unknown };

test("the demo's front page, light, dark and on a phone", async ({ page }) => {
  // The page the demo server shows at its bare domain (spec 011), drawn by
  // this client; the server's answer is stood in for, as the demo walk does.
  const offers = await doorOffers(page);
  await page.route("**/api/v1/demo", (route) => route.fulfill({ json: frontDoor(offers) }));
  const text = await labels(page);
  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible();
    await shoot(page, `front-page-${scheme}`);
  }
  await page.emulateMedia({ colorScheme: "light" });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1, name: text("demo.page.title") })).toBeVisible();
  await shoot(page, "front-page-phone");
  const sideways = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(sideways, "the front page scrolls sideways on a phone").toBeLessThanOrEqual(0);
});

test("the people and the settings, corrected in place, light and dark", async ({ page }) => {
  // Spec 009: a person's card, a value's box open on it, a department with
  // its head and its people, the approval tiers, and a customer's own screen.
  const token = await signIn(page);
  const text = await labels(page);
  const act = async (action: string, context: Record<string, unknown>): Promise<Row> => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return (await answer.json()) as Row;
  };

  // turkish-on-purpose: a Turkish laboratory's departments, people and customer.
  const laboratory = await act("departments.create", { code: "LAB", name: "Laboratuvar" });
  await act("departments.create", { code: "QC", name: "Kalite Kontrol" });
  // turkish-on-purpose: the people a Turkish laboratory has on its staff.
  const head = await act("employees.create", {
    name: "Ayşe Yılmaz",
    department: "LAB",
    position: "QUALITY_MANAGER",
    phone: "0212 555 01 01",
    hiredAt: "2019-03-01",
  });
  // turkish-on-purpose: the people a Turkish laboratory has on its staff.
  for (const [name, position] of [["Mehmet Demir", "ANALYST"], ["Zeynep Kaya", "LAB_TECHNICIAN"]] as const) {
    await act("employees.create", { name, department: "LAB", position, manager: head.id, hiredAt: "2023-09-11" });
  }
  await act("employees.name_head", { id: laboratory.id, head: head.id });
  await act("approvals.add_policy", {
    subject: "stock.adjustment",
    fromAmount: "5000",
    firstStep: "manager",
    secondStep: "owner",
  });
  // turkish-on-purpose: a Turkish customer and its address.
  await act("partners.create", {
    name: "Marmara Gıda A.Ş.",
    kind: "customer",
    taxNumber: "1234567890",
    city: "İstanbul",
  });

  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("/");
    await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible();

    await openEntry(page, text("employees.nav.employees"));
    // turkish-on-purpose: the name the picture opens; the first of the cells
    // that say it, because she is also the others' manager.
    await page.getByRole("cell", { name: "Ayşe Yılmaz" }).first().click();
    await expect(page.getByRole("heading").getByText(text("employees.archived.false"))).toBeVisible();
    await shoot(page, `employee-${scheme}`);

    await page
      .getByTitle(text("detail.correct").replace("{field}", text("employees.field.phone")), { exact: true })
      .click();
    await expect(page.getByLabel(text("employees.field.phone"), { exact: true })).toBeFocused();
    await shoot(page, `in-place-${scheme}`);
    await page.getByLabel(text("employees.field.phone"), { exact: true }).press("Escape");

    await openEntry(page, text("departments.nav.departments"));
    // turkish-on-purpose: the department the picture opens.
    await page.getByRole("cell", { name: "Laboratuvar", exact: true }).click();
    // turkish-on-purpose: one of its people, waited for before the picture.
    await expect(page.getByRole("cell", { name: "Zeynep Kaya" })).toBeVisible();
    await shoot(page, `department-${scheme}`);

    await openEntry(page, text("approvals.nav.tiers"));
    await expect(page.getByRole("row").nth(2)).toBeVisible();
    await shoot(page, `tiers-${scheme}`);

    await openEntry(page, text("partners.nav.partners"));
    // turkish-on-purpose: the customer the picture opens.
    await page.getByRole("cell", { name: "Marmara Gıda A.Ş." }).click();
    // turkish-on-purpose: its name, as the heading says it.
    await expect(page.getByRole("heading", { name: "Marmara Gıda A.Ş." })).toBeVisible();
    await shoot(page, `partner-${scheme}`);
  }
});

test("quotes, tax rates and currencies, light and dark", async ({ page }) => {
  // Spec 013: the quotes list with the year in figures, a quote with its
  // lines and totals, the tax rates and a currency with its rates.
  const token = await signIn(page);
  const text = await labels(page);
  const act = async (action: string, context: Record<string, unknown>): Promise<Row> => {
    const answer = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${token}` },
      data: { surfaceId: "", action, context },
    });
    expect(answer.ok(), `${action}: ${await answer.text()}`).toBeTruthy();
    return (await answer.json()) as Row;
  };
  // turkish-on-purpose: a Turkish laboratory's customer and what it quotes.
  const customer = await act("partners.create", { name: "Ege Su Arıtma Ltd.", kind: "customer" });
  const lines = [
    // turkish-on-purpose: what a Turkish laboratory quotes for.
    { description: "İçme suyu analizi (TS 266)", qty: "3", unitPrice: "1250", vatCode: "KDV20" },
    // turkish-on-purpose: what a Turkish laboratory quotes for.
    { description: "Numune alma ziyareti", qty: "1", unitPrice: "800", discount: "10", vatCode: "KDV20" },
    // turkish-on-purpose: what a Turkish laboratory quotes for.
    { description: "İngilizce rapor", qty: "1", unitPrice: "350", vatCode: "KDV10" },
  ];
  const made: Row[] = [];
  for (let n = 0; n < 3; n++) {
    const quote = await act("sales.create_quote", { partner: customer.id, validUntil: "2099-12-31" });
    for (const line of lines) await act("sales.add_line", { id: quote.id, ...line });
    made.push(quote);
  }
  const read = (id: string) => act("sales.quote", { id });
  const sent = await act("sales.send", { id: made[1]!.id, version: (await read(made[1]!.id)).version });
  await act("sales.accept", { id: made[1]!.id, version: sent.version });
  const lost = await act("sales.send", { id: made[2]!.id, version: (await read(made[2]!.id)).version });
  await act("sales.reject", { id: made[2]!.id, version: lost.version });
  await act("currency.set_rate", { currency: "EUR", rate: "38.4217" });

  for (const scheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("/");
    await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible();

    await openEntry(page, text("sales.nav.quotes"));
    await expect(page.getByText(text("sales.metric.win_rate"), { exact: true })).toBeVisible();
    await shoot(page, `quotes-${scheme}`);

    await page.getByRole("cell", { name: String(made[0]!.label), exact: true }).click();
    // turkish-on-purpose: one of its lines, waited for before the picture.
    await expect(page.getByRole("cell", { name: "İngilizce rapor" })).toBeVisible();
    await shoot(page, `quote-draft-${scheme}`);

    await openEntry(page, text("sales.nav.quotes"));
    await page.getByRole("cell", { name: String(made[1]!.label), exact: true }).click();
    await expect(page.getByRole("heading").getByText(text("sales.quote_state.accepted"))).toBeVisible();
    await shoot(page, `quote-accepted-${scheme}`);

    await openEntry(page, text("tax.nav.tax"));
    await expect(page.getByRole("heading", { name: text("tax.title.list") })).toBeVisible();
    await expect(page.getByRole("cell", { name: "KDV20A", exact: true })).toBeVisible();
    await shoot(page, `tax-${scheme}`);

    await openEntry(page, text("currency.nav.currency"));
    await expect(page.getByRole("heading", { name: text("currency.title.list") })).toBeVisible();
    await page.getByRole("cell", { name: "EUR", exact: true }).click();
    await expect(page.getByRole("heading", { name: "EUR" })).toBeVisible();
    await shoot(page, `currency-${scheme}`);
  }
});

/** The page as it is once nothing is moving. */
async function shoot(page: Page, name: string): Promise<void> {
  // Where the recipe said, through the config: this file is type-checked for
  // the browser and has no `process` to read an environment from.
  const out = String(test.info().config.metadata.shots ?? "../../../target/screenshots/now");
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(300);
  await page.screenshot({ path: `${out}/${name}.png` });
}
