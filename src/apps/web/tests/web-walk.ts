import { expect, test, type Page } from "@playwright/test";
import { labels, signIn, unique } from "./session";

// Shared seed for the public-site walks. Each spec is one flow. The site is
// `walk.localhost`; the signed-in app stays on 127.0.0.1 so an API call is
// not answered by the site.

export const SITE_HOST = "walk.localhost";

/// The port the e2e server listens on: XLARGE_E2E_PORT, as playwright.config.ts
/// reads it, or 3001. This project's `process` type has no `env`, so it is read
/// through `globalThis`. Two folders walking at once each set their own port.
export function walkPort(): string {
  const env = (globalThis as { process?: { env?: Record<string, string | undefined> } })
    .process?.env;
  return env?.XLARGE_E2E_PORT ?? "3001";
}

export function siteOrigin(): string {
  return `http://${SITE_HOST}:${walkPort()}`;
}

type Answer = { ok: boolean; status: number; body: unknown; raw: string };

export async function act(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<Answer> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  const raw = await response.text();
  let body: unknown = null;
  if (raw.length > 0) {
    try {
      body = JSON.parse(raw);
    } catch {
      body = raw;
    }
  }
  return { ok: response.ok(), status: response.status(), body, raw };
}

export async function must(answer: Answer, action: string): Promise<Record<string, any>> {
  expect(answer.ok, `${action}: ${answer.raw}`).toBeTruthy();
  return (answer.body ?? {}) as Record<string, any>;
}

type Row = { id?: string; title?: string; version?: number };

/** One site for every walk. A second save, after a re-read, covers a race. */
export async function ensureSite(page: Page, token: string): Promise<void> {
  // The eleven walks open together and all save the one site they share: the
  // first save makes the row or bumps its version and the rest lose the race,
  // so a stale save is read again and saved again until one lands. A refusal
  // that is not the race (a bad domain, say) still fails (found 2026-11-15,
  // served mode, where eleven folders' walks met the same site at once).
  let refused = "";
  for (let attempt = 0; attempt < 8; attempt += 1) {
    const read = await act(page, token, "website.site", {});
    expect(read.ok, read.raw).toBeTruthy();
    const row = read.body as Row | null;
    const saved = await act(page, token, "website.save_site", {
      title: row?.title && row.title.length > 0 ? row.title : "Walk",
      domain: SITE_HOST,
      ...(row?.id ? { version: row.version } : {}),
    });
    if (saved.ok) {
      return;
    }
    refused = saved.raw;
    // Only the race is retried: a version that moved, a row that another walk
    // made between the read and the create, or a database busy with the others.
    if (
      !saved.raw.includes("website.stale") &&
      !saved.raw.includes("already exists") &&
      !saved.raw.includes("db.busy")
    ) {
      break;
    }
    await new Promise((waited) => setTimeout(waited, 50 * (attempt + 1)));
  }
  expect(false, refused).toBeTruthy();
}

export async function openWalk(page: Page): Promise<{
  token: string;
  text: (code: string) => string;
  stamp: string;
  origin: string;
  call: (action: string, context: Record<string, unknown>) => Promise<Answer>;
}> {
  test.setTimeout(90_000);
  const token = await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  await ensureSite(page, token);
  const call = (action: string, context: Record<string, unknown>) =>
    act(page, token, action, context);
  return { token, text, stamp, origin: siteOrigin(), call };
}

/** A published listing at `priceKurus` whole kurus. The slug is `w-{stamp}`. */
export async function publishGoods(
  call: (action: string, context: Record<string, unknown>) => Promise<Answer>,
  stamp: string,
  name: string,
  priceKurus: number,
): Promise<{ slug: string; sku: string }> {
  const sku = `W${stamp}`.slice(0, 24);
  const slug = `w-${stamp}`;
  await must(await call("products.create", { sku, name, unit: "PCS" }), "products.create");
  const listing = await must(
    await call("website.create_listing", { sku, slug, priceKurus, description: name }),
    "website.create_listing",
  );
  await must(
    await call("website.update_listing", {
      id: listing.id,
      version: listing.version,
      published: true,
    }),
    "website.update_listing",
  );
  return { slug, sku };
}

/** The editor's own pointer handlers. A real drag posts the form. */
export async function dropOnto(page: Page, from: string, onto: string): Promise<void> {
  const posted = page.waitForResponse(
    (response) => response.request().method() === "POST" && response.url().includes("/edit/"),
    { timeout: 15_000 },
  );
  const start = await page.locator(from).boundingBox();
  const end = await page.locator(onto).boundingBox();
  if (!start || !end) {
    throw new Error(`drag ${from} onto ${onto}`);
  }
  await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2);
  await page.mouse.down();
  await page.mouse.move(end.x + end.width / 2, end.y + end.height / 2, { steps: 8 });
  await page.mouse.up();
  await posted;
}
