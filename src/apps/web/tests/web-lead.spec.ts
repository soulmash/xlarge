import { expect, test } from "@playwright/test";
import { must, openWalk } from "./web-walk";

// A website lead is offered to the reseller of that city, who accepts it in the portal.

test("a reseller accepts a website lead in the portal", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const city = `Kent${stamp}`;
  const person = `Walk lead ${stamp}`;
  const form = await must(await call("crm.form", {}), "crm.form");
  const version = form.version === 0 ? 1 : form.version;
  const opened = await call("crm.set_form", { version, open: true });
  if (!opened.ok) {
    const again = await must(await call("crm.form", {}), "crm.form");
    await must(await call("crm.set_form", { version: again.version, open: true }), "crm.set_form");
  }
  const partner = await must(
    await call("partners.create", {
      name: `Walk reseller ${stamp}`,
      kind: "customer",
      country: "TR",
      city,
    }),
    "partners.create",
  );
  await must(await call("dealers.mark", { partner: partner.id }), "dealers.mark");
  const issued = await must(
    await call("customer_portal.issue", { partner: partner.id }),
    "customer_portal.issue",
  );
  const slug = `ask-${stamp}`;
  const created = await must(
    await call("website.create", { slug, title: `Ask ${stamp}` }),
    "website.create",
  );
  const published = await must(
    await call("website.update", { id: created.id, version: created.version, published: true }),
    "website.update",
  );
  await must(
    await call("website.save_blocks", {
      id: created.id,
      version: published.version,
      blocks: [{ kind: "form", body: {} }],
    }),
    "website.save_blocks",
  );

  await page.goto(`${origin}/${slug}`);
  await page.locator('input[name="name"]').fill(person);
  await page.locator('input[name="email"]').fill(`lead-${stamp}@example.com`);
  await page.locator('textarea[name="message"]').fill("A bench question");
  await page.locator('input[name="country"]').fill("TR");
  await page.locator('input[name="city"]').fill(city);
  const captcha = page.locator('input[name="captcha"]');
  const question = await page.locator("label", { has: captcha }).innerText();
  const numbers = question.match(/\d+/g);
  expect(numbers && numbers.length >= 2, question).toBeTruthy();
  await captcha.fill(String(Number(numbers?.[0]) + Number(numbers?.[1])));
  await page.getByRole("button", { name: text("website.form.send") }).click();
  await expect(page.getByText(text("crm.form.thanks"))).toBeVisible();

  const portal = await page.request.post("/api/v1/action", {
    data: { surfaceId: "", action: "customer_portal.open", context: { link: issued.secret } },
  });
  const portalRaw = await portal.text();
  expect(portal.ok(), portalRaw).toBeTruthy();
  const session = JSON.parse(portalRaw) as { token?: string };
  expect(session.token, "a portal session").toBeTruthy();
  await page.setExtraHTTPHeaders({ authorization: `Bearer ${session.token}` });
  await page.goto(`${origin}/portal/leads`);
  const article = page.locator("article", { has: page.getByRole("heading", { name: person }) });
  await article.getByRole("button", { name: text("dealers.lead.accept") }).click();
  await expect(article).toContainText(text("dealers.lead.accepted"));
});
