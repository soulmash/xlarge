import { expect, test, type Page } from "@playwright/test";
import { doorOffers, frontDoor, labels, openEntry, signIn } from "./session";

// Every page under the door's content policy. The policy
// is the door's: the development server sends none, so this walk means
// something only against the client built for release and served by the
// binary (`just csp-walk`, or `XLARGE_E2E_WEB`); a page that comes with no
// policy skips it. The browser reports every refusal twice, as a
// `securitypolicyviolation` event and as a console error; either fails the
// walk.

/** Every refusal the policy makes on this page, across its navigations. */
async function refusals(page: Page): Promise<string[]> {
  const seen: string[] = [];
  await page.exposeFunction("__xlargeRefused", (line: string) => {
    seen.push(line);
  });
  await page.addInitScript(() => {
    document.addEventListener("securitypolicyviolation", (event) => {
      const tell = (window as unknown as { __xlargeRefused: (line: string) => void }).__xlargeRefused;
      tell(`${event.effectiveDirective} ${event.blockedURI} at ${event.sourceFile}:${event.lineNumber}`);
    });
  });
  page.on("console", (message) => {
    if (/content security policy/i.test(message.text())) seen.push(message.text());
  });
  return seen;
}

test.beforeEach(async ({ request }) => {
  const page = await request.get("/");
  const served = page.headers()["content-security-policy"] !== undefined;
  test.skip(!served, "the policy is the door's; run just csp-walk");
});

test("an inline script is refused, and this walk sees the refusal", async ({ page }) => {
  const refused = await refusals(page);
  await page.goto("/");
  await page.evaluate(() => {
    const script = document.createElement("script");
    script.textContent = "window.__ran = true";
    document.body.append(script);
  });
  await expect.poll(() => refused.length).toBeGreaterThan(0);
  expect(await page.evaluate(() => (window as unknown as { __ran?: boolean }).__ran)).toBeUndefined();
});

test("the front page draws under the policy", async ({ page }) => {
  const refused = await refusals(page);
  const offers = await doorOffers(page);
  await page.route("**/api/v1/demo", (route) => {
    if (route.request().method() === "GET") return route.fulfill({ json: frontDoor(offers) });
    return route.fulfill({ json: {} });
  });
  const answer = await page.goto("/");
  const policy = answer?.headers()["content-security-policy"] ?? "";
  expect(policy).toContain("script-src 'self'");
  expect(policy).toContain("connect-src 'self'");
  const text = await labels(page);
  await expect(page.getByRole("heading", { name: text("demo.page.title") }).first()).toBeVisible();
  await page.waitForLoadState("networkidle");
  expect(refused).toEqual([]);
});

test("signing in, Today, a list and a form draw under the policy", async ({ page }) => {
  const refused = await refusals(page);
  await signIn(page);
  const text = await labels(page);

  await openEntry(page, text("shell.nav.dashboard"));
  await expect(page.getByRole("heading", { name: text("shell.title.dashboard") }).first()).toBeVisible();

  await openEntry(page, text("partners.nav.partners"));
  await expect(page.getByRole("heading", { name: text("partners.title.list") })).toBeVisible();

  await page.getByRole("button", { name: text("partners.action.create") }).click();
  await expect(page.getByLabel(text("partners.field.name"))).toBeVisible();

  await page.waitForLoadState("networkidle");
  expect(refused).toEqual([]);
});
