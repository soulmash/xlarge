import { expect, test, type Page } from "@playwright/test";
import { DEVELOPER_EMAIL, DEVELOPER_PASSWORD, labels, revealEntry, signIn } from "./session";

// A workspace as a connector for agents outside (spec 036, ADR 0035). The
// owner opens it on their screen; a program — Claude, played here by the walk
// — registers itself and sends a person to the product's own consent screen;
// the person signs in there first, agrees, and is sent back to the program
// with a code, which the program trades for a token and reads the workspace
// with over MCP. The program asks to read and to write two modules; the person
// keeps reading ticked and chooses one module, and the token says so (spec
// 211). The person then ends it from their own list. Nothing leaves
// this machine: the program's address is answered by the walk. Walked at a
// phone's width and a laptop's, and photographed.

const CLAUDE = "https://claude.ai/api/mcp/auth_callback";
const VERIFIER = "a-verifier-long-enough-to-be-one-of-forty-three-characters";

/** The S256 challenge a verifier makes (RFC 7636). */
async function challengeOf(page: Page, verifier: string): Promise<string> {
  return page.evaluate(async (verifier) => {
    const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier));
    return btoa(String.fromCharCode(...new Uint8Array(digest)))
      .replace(/\+/g, "-")
      .replace(/\//g, "_")
      .replace(/=+$/, "");
  }, verifier);
}

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  // The shell first: after a reload the menu is drawn a moment later.
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`a person lets Claude read and write less than it asked, and ends it (${name})`, async ({ page, browser }) => {
    await page.setViewportSize({ width, height });
    await signIn(page);
    const text = await labels(page);

    // The owner opens the workspace to agents outside.
    await menu(page, text("agents.nav.connector"));
    await expect(page.getByRole("heading", { name: text("agents.title.connector") }).first()).toBeVisible();
    const opened = await page.request.post("/api/v1/action", {
      headers: { authorization: `Bearer ${await page.evaluate(() => sessionStorage.getItem("xlarge.session"))}` },
      data: { surfaceId: "", action: "agents.connector", context: {} },
    });
    const shown = await opened.json();
    if (shown.setting.open !== true) {
      const switched = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${await page.evaluate(() => sessionStorage.getItem("xlarge.session"))}` },
        data: {
          surfaceId: "",
          action: "agents.set_connector",
          context: { open: true, version: shown.setting.version },
        },
      });
      // Two walks may open it at the same moment; one finds it opened.
      expect([200, 409]).toContain(switched.status());
    }
    // Read again, open, from the menu.
    await page.reload();
    await menu(page, text("agents.nav.connector"));
    await expect(page.getByRole("heading", { name: text("agents.title.connector") }).first()).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`connector-owner-${name}.png`) });

    // The program: where to sign in, then registering itself.
    const resource = await page.request.get("/.well-known/oauth-protected-resource/mcp");
    expect(resource.ok(), await resource.text()).toBeTruthy();
    const scopes = (await resource.json()).scopes_supported as string[];
    expect(scopes[0]).toBe("xl.read");
    expect(scopes).toContain("xl.write.crm");
    expect(scopes).toContain("xl.write.partners");
    const registered = await page.request.post("/oauth/register", {
      data: { client_name: "Claude", redirect_uris: [CLAUDE], token_endpoint_auth_method: "none" },
    });
    expect(registered.status()).toBe(201);
    const client = (await registered.json()).client_id as string;

    // The person, in a browser not signed in, is sent by the program to the
    // product: the sign-in first, and the consent screen after it.
    const person = await browser.newContext({ viewport: { width, height } });
    const consent = await person.newPage();
    let cameBack = "";
    await consent.route("https://claude.ai/**", async (route) => {
      cameBack = route.request().url();
      await route.fulfill({ status: 200, contentType: "text/plain", body: "back at the program" });
    });
    const challenge = await challengeOf(page, VERIFIER);
    await consent.goto(
      `/oauth/authorize?response_type=code&client_id=${client}&redirect_uri=${encodeURIComponent(CLAUDE)}` +
        `&code_challenge=${challenge}&code_challenge_method=S256&state=walk` +
        `&scope=${encodeURIComponent("xl.read xl.write.crm xl.write.partners")}`,
    );
    await consent.getByLabel(text("auth.field.email")).fill(DEVELOPER_EMAIL);
    await consent.getByLabel(text("auth.field.password")).fill(DEVELOPER_PASSWORD);
    await consent.getByRole("button", { name: text("auth.action.sign_in"), exact: true }).click();
    await expect(consent.getByRole("heading", { name: "Claude" }).first()).toBeVisible({ timeout: 15_000 });
    await expect(consent.getByText("claude.ai").first()).toBeVisible();
    await expect(consent.getByText(text("agents.connect.text"))).toBeVisible();
    // Reading ticked; each module asked for offered, none chosen.
    await expect(consent.getByLabel(text("agents.field.connect_reading"))).toBeChecked();
    const writes = consent.getByLabel(text("agents.field.connect_writes"));
    await expect(writes).toBeVisible();
    await expect(writes.locator("option", { hasText: "xl.write.crm" })).toHaveCount(1);
    await expect(writes.locator("option", { hasText: "xl.write.partners" })).toHaveCount(1);
    expect(await writes.evaluate((box) => (box as HTMLSelectElement).selectedOptions.length)).toBe(0);
    // Less than asked: CRM, and not partners.
    await writes.selectOption(["xl.write.crm"]);
    await consent.screenshot({ path: test.info().outputPath(`connector-consent-${name}.png`) });
    await consent.getByRole("button", { name: text("agents.action.connect"), exact: true }).click();
    await expect.poll(() => cameBack, { timeout: 15_000 }).toContain("code=");
    const back = new URL(cameBack);
    expect(back.searchParams.get("state")).toBe("walk");
    const code = back.searchParams.get("code") ?? "";
    await person.close();

    // The program's code, for a token, and the workspace read with it.
    const tokens = await page.request.post("/oauth/token", {
      form: {
        grant_type: "authorization_code",
        code,
        redirect_uri: CLAUDE,
        client_id: client,
        code_verifier: VERIFIER,
      },
    });
    expect(tokens.ok(), await tokens.text()).toBeTruthy();
    const granted = await tokens.json();
    expect(granted.scope).toBe("xl.read xl.write.crm");
    const access = granted.access_token as string;
    const listed = await page.request.post("/mcp", {
      headers: {
        authorization: `Bearer ${access}`,
        "mcp-protocol-version": "2026-07-28",
        "mcp-method": "tools/list",
        accept: "application/json, text/event-stream",
      },
      data: {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/list",
        params: { _meta: { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } },
      },
    });
    expect(listed.ok(), await listed.text()).toBeTruthy();
    const names = ((await listed.json()).result.tools as { name: string }[]).map((tool) => tool.name);
    expect(names).toContain("partners_list");
    expect(names).toContain("crm_create");
    expect(names).not.toContain("partners_create");

    // The person ends it from their own list.
    await page.reload();
    await menu(page, text("agents.nav.connectors"));
    await expect(page.getByRole("heading", { name: text("agents.title.connectors") }).first()).toBeVisible();
    await page.getByRole("row").filter({ hasText: "Claude" }).first().click();
    // Its own screen, headed by the program's name.
    await expect(page.getByRole("heading", { name: "Claude" }).first()).toBeVisible();
    await expect(page.getByRole("button", { name: text("agents.action.disconnect"), exact: true })).toBeVisible();
    await page.screenshot({ path: test.info().outputPath(`connector-connected-${name}.png`) });
    await page.getByRole("button", { name: text("agents.action.disconnect"), exact: true }).click();
    await expect(page.getByRole("heading", { name: text("agents.title.connectors") }).first()).toBeVisible();
    await expect
      .poll(async () => {
        const after = await page.request.post("/mcp", {
          headers: {
            authorization: `Bearer ${access}`,
            "mcp-protocol-version": "2026-07-28",
            "mcp-method": "tools/list",
          },
          data: {
            jsonrpc: "2.0",
            id: 2,
            method: "tools/list",
            params: { _meta: { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } },
          },
        });
        return after.status();
      })
      .toBe(401);
  });
}
