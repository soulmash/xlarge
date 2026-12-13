import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";
import { labels, revealEntry, signIn, unique } from "./session";

// WhatsApp on the lead and the deal (spec 175), walked at a phone's width and
// a laptop's: the setup screen's cost and opt-in words and Meta's rate table,
// switch off and on; a lead with two customer messages and a reply, the window
// open with its time left; the same thread with the window shut, the send
// button gone and its reason shown; the same thread on the deal; and a
// username with no number, which shows the profile name and no link.

const TARGET = join(dirname(fileURLToPath(import.meta.url)), "../../../../target");
const APP_SECRET = "walk-whatsapp-secret";
const PHONE_ID = "123456789012345";

/**
 * A whole screen, not only its first viewport. The workspace keeps the menu in
 * a drawer and the screen in its own scroll box under a header, so `fullPage`
 * alone saves the top of it. The boxes are opened for the picture and put back
 * exactly as the client drew them.
 */
async function picture(page: Page, what: string, width: number): Promise<void> {
  await page.evaluate(() => {
    const main = document.querySelector<HTMLElement>("main");
    const box = main?.parentElement as HTMLElement | null;
    const shell = box?.parentElement as HTMLElement | null;
    const aside = shell?.querySelector<HTMLElement>("aside");
    document.documentElement.style.height = "auto";
    document.body.style.height = "auto";
    for (const element of [shell, box]) {
      if (!element) continue;
      element.style.height = "auto";
      element.style.minHeight = "100vh";
      element.style.overflow = "visible";
    }
    if (main) {
      main.style.height = "auto";
      main.style.overflowY = "visible";
      main.style.overflowX = "visible";
      main.scrollTop = 0;
    }
    if (aside) {
      // The menu stays the height of the window; only the screen gets longer.
      aside.style.height = `${window.innerHeight}px`;
      aside.style.overflow = "hidden";
    }
  });
  await page.waitForTimeout(50);
  await page.screenshot({ path: join(TARGET, `whatsapp-${what}-${width}.png`), fullPage: true });
  await page.evaluate(() => {
    const main = document.querySelector<HTMLElement>("main");
    const box = main?.parentElement as HTMLElement | null;
    const shell = box?.parentElement as HTMLElement | null;
    const aside = shell?.querySelector<HTMLElement>("aside");
    document.documentElement.style.height = "";
    document.body.style.height = "";
    for (const element of [shell, box]) {
      if (!element) continue;
      element.style.height = "";
      element.style.minHeight = "";
      element.style.overflow = "";
    }
    if (main) {
      main.style.height = "";
      main.style.overflowY = "";
      main.style.overflowX = "";
    }
    if (aside) {
      aside.style.height = "";
      aside.style.overflow = "";
    }
  });
}

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}`, "x-xl-language": "tr" },
    data: { surfaceId: "", action, context },
  });
  const body = await response.text();
  expect(response.ok(), `${action}: ${body}`).toBeTruthy();
  return JSON.parse(body) as Record<string, unknown>;
}

async function menu(page: Page, label: string): Promise<void> {
  const text = await labels(page);
  await expect(page.getByRole("button", { name: text("shell.account"), exact: true })).toBeVisible({
    timeout: 15_000,
  });
  const entry = page.getByRole("button", { name: label, exact: true });
  if (!(await entry.isVisible())) await revealEntry(page, entry, label);
  await entry.click();
}

/** One call Meta would make, signed over the exact bytes. */
async function sign(raw: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(APP_SECRET),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(raw)));
  return `sha256=${[...mac].map((byte) => byte.toString(16).padStart(2, "0")).join("")}`;
}

async function incoming(
  page: Page,
  message: {
    id: string;
    user: string;
    phone?: string;
    name: string;
    body: string;
    at: number;
  },
): Promise<void> {
  const contact = {
    profile: { name: message.name },
    ...(message.phone ? { wa_id: message.phone } : {}),
    user_id: message.user,
  };
  const said = {
    ...(message.phone ? { from: message.phone } : {}),
    from_user_id: message.user,
    id: message.id,
    timestamp: String(message.at),
    type: "text",
    text: { body: message.body },
  };
  const raw = JSON.stringify({
    object: "whatsapp_business_account",
    entry: [
      {
        id: "WABA",
        changes: [
          {
            field: "messages",
            value: {
              messaging_product: "whatsapp",
              metadata: { display_phone_number: "15550783881", phone_number_id: PHONE_ID },
              contacts: [contact],
              messages: [said],
              statuses: [],
            },
          },
        ],
      },
    ],
  });
  const signature = await sign(raw);
  const response = await page.request.post("/api/v1/whatsapp", {
    headers: { "content-type": "application/json", "x-hub-signature-256": signature },
    data: raw,
  });
  expect(response.ok(), `incoming: ${await response.text()}`).toBeTruthy();
}

for (const [width, height, name] of [
  [390, 844, "phone"],
  [1280, 800, "desktop"],
] as const) {
  test(`the WhatsApp thread, its window and the old link (${name})`, async ({ page }) => {
    test.setTimeout(180_000);
    await page.setViewportSize({ width, height });
    mkdirSync(TARGET, { recursive: true });
    const token = await signIn(page);
    const text = await labels(page);
    const leftWords = () => text("crm.text.whatsapp_window_left").split("{")[0]?.trim() ?? "";
    const profileWords = () => text("crm.text.whatsapp_profile").split("{")[0]?.trim() ?? "";
    const stamp = unique();
    const title = `WhatsApp lead ${stamp}`;
    const phone = `90532${stamp.slice(-7)}`;
    const oldLink = page.locator(`a[href="https://wa.me/${phone}"]`);
    const profile = `Ada WhatsApp ${stamp}`;
    const otherProfile = `Grace Username ${stamp}`;
    const firstWords = `Hello from ${stamp}`;
    const laterWords = `Again from ${stamp}`;
    const replyWords = `Answer from us ${stamp}`;
    const noNumberWords = `Username only ${stamp}`;
    const now = Math.floor(Date.now() / 1000);
    // The customer wrote twice just inside the 24-hour window, so the reply
    // goes now and the window shuts while the walk is still looking at it.
    // This is the only way to see the same thread both open and shut without
    // moving the server's clock.
    const closingIn = 90;
    const firstAt = now - 24 * 60 * 60 + closingIn - 8;
    const secondAt = now - 24 * 60 * 60 + closingIn;
    const closesAt = secondAt + 24 * 60 * 60;

    // A lead the workspace already has, with a number, and no thread yet.
    const lead = await call(page, token, "crm.create", { title, phone: `+${phone}` });

    // The walks share one server: leave the channel off, as a first visit
    // finds it, before walking this width.
    const before = await call(page, token, "crm.whatsapp", {});
    if (before.open === true) {
      await call(page, token, "crm.set_whatsapp", {
        open: false,
        publicUrl: before.publicUrl,
        phoneNumberId: before.phoneNumberId,
        version: before.version,
      });
    }

    // The owner's screen says who pays, what the opt-in duty is, and where
    // Meta's rates are; it quotes no figure of its own. The switch is off.
    await menu(page, text("crm.nav.whatsapp"));
    await expect(page.getByRole("heading", { level: 1, name: text("crm.title.whatsapp") })).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_cost"))).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_opt_in"))).toBeVisible();
    await expect(
      page.locator(
        'a[href="https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing"]',
      ),
    ).toBeVisible();
    const settings = page.locator("form").filter({ has: page.getByLabel(text("crm.field.access_token")) });
    await expect(settings.getByLabel(text("crm.field.open"), { exact: true })).not.toBeChecked();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "setup-off", width);

    // The old link stays while the switch is off, and for a first message.
    await menu(page, text("crm.nav.leads"));
    await page.getByRole("article").filter({ hasText: title }).click();
    await expect(page.getByRole("heading", { level: 1, name: new RegExp(title) })).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_off_channel"))).toBeVisible();
    await expect(oldLink).toBeVisible();
    await expect(page.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true })).toHaveCount(0);

    // The owner turns it on with the values their Meta app holds. The same
    // cost, duty and rate table stay on screen, and the switch is on.
    await menu(page, text("crm.nav.whatsapp"));
    await expect(page.getByText(text("crm.text.whatsapp_cost"))).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_opt_in"))).toBeVisible();
    await settings.getByLabel(text("crm.field.open"), { exact: true }).check();
    await settings.getByLabel(text("crm.field.public_url"), { exact: true }).fill("https://acme.example");
    await settings.getByLabel(text("crm.field.phone_number_id"), { exact: true }).fill(PHONE_ID);
    await settings.getByLabel(text("crm.field.access_token"), { exact: true }).fill("walk-access-token");
    await settings.getByLabel(text("crm.field.app_secret"), { exact: true }).fill(APP_SECRET);
    await settings.getByLabel(text("crm.field.verify_token"), { exact: true }).fill("walk-verify-token");
    const saving = page.waitForResponse(
      (response) =>
        response.request().method() === "POST" &&
        (response.request().postData() ?? "").includes("crm.set_whatsapp"),
    );
    await settings.getByRole("button", { name: text("crm.action.set_whatsapp"), exact: true }).click();
    expect((await saving).ok()).toBe(true);
    await expect(settings.getByLabel(text("crm.field.open"), { exact: true })).toBeChecked();
    await expect(page.getByText(text("crm.text.whatsapp_cost"))).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_opt_in"))).toBeVisible();
    await expect(
      page.locator(
        'a[href="https://developers.facebook.com/documentation/business-messaging/whatsapp/pricing"]',
      ),
    ).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "setup-on", width);

    // The customer wrote twice, the last a minute before the window shuts.
    await incoming(page, {
      id: `wamid.first.${stamp}`,
      user: `US.old.${stamp}`,
      phone,
      name: profile,
      body: firstWords,
      at: firstAt,
    });
    await incoming(page, {
      id: `wamid.later.${stamp}`,
      user: `US.old.${stamp}`,
      phone,
      name: profile,
      body: laterWords,
      at: secondAt,
    });
    await menu(page, text("crm.nav.leads"));
    await page.getByRole("article").filter({ hasText: title }).click();
    await expect(page.getByText(firstWords)).toBeVisible();
    await expect(page.getByText(laterWords)).toBeVisible();
    await expect(page.getByText(new RegExp(leftWords()))).toBeVisible();
    await expect(page.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true })).toBeVisible();
    await expect(page.locator('a[href^="https://wa.me/"]')).toHaveCount(0);

    // A person answers inside the window. Meta is the walk's fake, so no
    // message leaves this machine; the reply is kept on the thread.
    const sendForm = page.locator("form").filter({
      has: page.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true }),
    });
    await sendForm.getByLabel(text("crm.field.whatsapp"), { exact: true }).fill(replyWords);
    const sending = page.waitForResponse(
      (response) =>
        response.request().method() === "POST" &&
        (response.request().postData() ?? "").includes("crm.send_whatsapp"),
    );
    await sendForm.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true }).click();
    expect((await sending).ok()).toBe(true);
    await expect(page.getByText(replyWords)).toBeVisible();
    await expect(page.getByRole("cell", { name: text("crm.whatsapp.out"), exact: true })).toBeVisible();
    await expect(page.getByText(firstWords)).toBeVisible();
    await expect(page.getByText(laterWords)).toBeVisible();
    await expect(page.getByText(new RegExp(leftWords()))).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "lead-open", width);

    // The lead's deal shows the same three messages, and the same open window.
    const shown = await call(page, token, "crm.lead", { id: lead.id });
    const won = await call(page, token, "crm.win", { id: lead.id, version: shown.version });
    await call(page, token, "crm.make_partner", { id: lead.id, version: won.version });
    await menu(page, text("crm.nav.deals"));
    await page.getByRole("row").filter({ hasText: title }).click();
    await expect(page.getByRole("heading", { level: 1, name: new RegExp(title) })).toBeVisible();
    await expect(page.getByText(firstWords)).toBeVisible();
    await expect(page.getByText(laterWords)).toBeVisible();
    await expect(page.getByText(replyWords)).toBeVisible();
    await expect(page.getByText(new RegExp(leftWords()))).toBeVisible();
    await expect(page.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "deal", width);

    // The window shuts: the same two messages and the reply stay, the send
    // button goes, its reason is shown, and the old link is back.
    const left = closesAt * 1000 - Date.now() + 2_000;
    if (left > 0) await page.waitForTimeout(left);
    await menu(page, text("crm.nav.leads"));
    await page.getByRole("article").filter({ hasText: title }).click();
    await expect(page.getByText(firstWords)).toBeVisible();
    await expect(page.getByText(laterWords)).toBeVisible();
    await expect(page.getByText(replyWords)).toBeVisible();
    await expect(page.getByText(text("crm.text.whatsapp_window_closed"))).toBeVisible();
    await expect(page.getByRole("button", { name: text("crm.action.whatsapp_send"), exact: true })).toHaveCount(0);
    await expect(oldLink).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "lead-closed", width);

    // A username with no number shows the profile name and draws no link,
    // because the old link needs a number.
    await incoming(page, {
      id: `wamid.name.${stamp}`,
      user: `US.name.${stamp}`,
      name: otherProfile,
      body: noNumberWords,
      at: Math.floor(Date.now() / 1000),
    });
    await menu(page, text("crm.nav.leads"));
    await page.getByRole("article").filter({ hasText: otherProfile }).click();
    await expect(page.getByRole("heading", { level: 1, name: new RegExp(otherProfile) })).toBeVisible();
    await expect(page.getByText(otherProfile).first()).toBeVisible();
    await expect(page.getByText(noNumberWords)).toBeVisible();
    await expect(page.getByText(new RegExp(profileWords()))).toBeVisible();
    await expect(page.locator('a[href^="https://wa.me/"]')).toHaveCount(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    await picture(page, "no-number", width);
  });
}
