import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, DEVELOPER_PASSWORD, labels, revealEntry, signIn, signOut, unique } from "./session";

// Single sign-on for a workspace (spec 074). The owner connects the
// workspace's provider on their screen and is shown the address to give it;
// the sign-in screen then offers "Continue with Acme"; a person invited
// earlier leaves for the provider and comes back signed in, without a code.
//
// The provider is the walk's fake one (`XLARGE_WALK_PROVIDER`, a debug build
// only): its server half answers inside the server's own process, and its
// sign-in page is this walk, which intercepts the browser at the provider and
// sends it back with a code it writes from the request — the person, and the
// request's nonce, client, return address and PKCE challenge. Walked at a
// phone's width and a laptop's, and photographed.

const PROVIDER = "https://idp.walk.example";

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** The provider's sign-in page, as the person at it: signed in as `email`,
 *  sent back to the return address the request named. */
async function theProvider(page: Page, email: string): Promise<void> {
  await page.route(`${PROVIDER}/**`, async (route) => {
    const asked = new URL(route.request().url()).searchParams;
    const written = {
      email,
      sub: `walk-${email}`,
      nonce: asked.get("nonce"),
      client_id: asked.get("client_id"),
      redirect_uri: asked.get("redirect_uri"),
      code_challenge: asked.get("code_challenge"),
    };
    // base64url, unpadded: the words are plain ASCII.
    const encoded = btoa(JSON.stringify(written)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
    const code = `walk.${encoded}`;
    const back = new URL(asked.get("redirect_uri") ?? "");
    back.searchParams.set("code", code);
    back.searchParams.set("state", asked.get("state") ?? "");
    await route.fulfill({ status: 302, headers: { location: back.toString() } });
  });
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the owner connects single sign-on and an invited person comes in with it (${name})`, async ({
    page,
    baseURL,
  }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width, height });
    const owner = await signIn(page);
    const text = await labels(page);

    // Somebody invited, with no password and no code.
    const email = `sso-${unique()}@example.com`;
    const invited = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${owner}` },
      data: { surfaceId: "", action: "identity.invite", context: { email, name: "Ayse", role: "staff" } },
    });
    expect(invited.ok(), await invited.text()).toBeTruthy();

    // The owner's screen: the address to give the provider, then what it gave.
    // The client's own address: vite's 1420 under `just e2e`, the server's
    // port when it serves the built client (`just rehearse served-client`).
    await menu(page, text("identity.nav.single_sign_on"));
    await expect(page.getByText(`${baseURL}/sso`)).toBeVisible();
    await page.getByLabel(text("identity.field.sso_issuer")).fill(PROVIDER);
    await page.getByLabel(text("identity.field.sso_client_id")).fill("xl-walk");
    await page.getByLabel(text("identity.field.sso_client_secret")).fill("walk-secret");
    await page.getByLabel(text("identity.field.sso_name")).fill("Acme");
    await page.getByLabel(text("identity.field.sso_domains")).fill("example.com");
    await page
      .getByRole("button", { name: text("identity.action.connect_single_sign_on"), exact: true })
      .click();
    // What the provider's published configuration said, read once.
    await expect(page.getByText(`${PROVIDER}/token`)).toBeVisible();
    await expect(page.getByText(`${PROVIDER}/authorize`)).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`single-sign-on-connected-${name}.png`) });

    // Signed out: the door offers the provider by the name the owner gave it.
    await signOut(page, text);
    const button = page.getByRole("button", {
      name: text("auth.action.sign_in_with").replace("{name}", "Acme"),
      exact: true,
    });
    await expect(button).toBeVisible({ timeout: 15_000 });
    await page.screenshot({ path: test.info().outputPath(`single-sign-on-door-${name}.png`) });

    // To the provider and back: signed in, the invitation finished.
    await theProvider(page, email);
    await button.click();
    await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
      timeout: 15_000,
    });
    expect(new URL(page.url()).pathname, "the code left the address bar").toBe("/");
    expect(page.url()).not.toContain("code=");
    const session = await page.evaluate(() => window.sessionStorage.getItem("xlarge.session"));
    // The owner signed out above, which ended that session: a new one.
    const again = await page.request.post("/api/v1/action", {
      data: {
        surfaceId: "auth.sign-in",
        action: "auth.sign_in",
        context: { email: DEVELOPER_EMAIL, password: DEVELOPER_PASSWORD },
      },
    });
    expect(again.ok(), await again.text()).toBeTruthy();
    const ownerAgain = ((await again.json()) as { token: string }).token;
    const people = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${ownerAgain}` },
      data: { surfaceId: "", action: "identity.list", context: { query: email } },
    });
    expect(people.ok(), await people.text()).toBeTruthy();
    const rows = ((await people.json()) as { rows?: { email: string; state: string }[] }).rows ?? [];
    expect(rows.find((row) => row.email === email)?.state, "the invitation is finished").toBe("active");
    expect(session).not.toBeNull();
    await page.screenshot({ path: test.info().outputPath(`single-sign-on-in-${name}.png`) });

    // The owner takes it away again, so the next walk starts from nothing.
    const gone = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${ownerAgain}` },
      data: { surfaceId: "", action: "identity.disconnect_single_sign_on", context: {} },
    });
    expect(gone.ok(), await gone.text()).toBeTruthy();
  });
}
