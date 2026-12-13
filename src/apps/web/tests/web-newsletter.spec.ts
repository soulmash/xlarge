import { expect, test } from "@playwright/test";
import { must, openWalk, SITE_HOST } from "./web-walk";

// Double opt-in: the confirm and stop links are in the mail, and a local host is http.

test("a visitor signs up to the list and then unsubscribes", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const slug = `news-${stamp}`;
  const created = await must(
    await call("website.create", { slug, title: `News ${stamp}` }),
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
      blocks: [{ kind: "subscribe", body: {} }],
    }),
    "website.save_blocks",
  );
  const email = `list-${stamp}@example.com`;

  await page.goto(`${origin}/${slug}`);
  await page.locator('input[name="email"]').fill(email);
  await page.getByRole("button", { name: text("website.newsletter.send") }).click();
  await expect(page.getByText(text("website.newsletter.asked"))).toBeVisible();

  const listed = await must(await call("mail.list", { limit: 20 }), "mail.list");
  const row = (listed.rows as { id: string; address?: string }[]).find((mail) => mail.address === email);
  expect(row, email).toBeTruthy();
  const opened = await must(await call("mail.one", { id: row?.id }), "mail.one");
  const body = String(opened.body);
  const confirm = body.match(new RegExp(`http://${SITE_HOST}:\\d+/newsletter/confirm\\?t=\\S+`));
  const stop = body.match(new RegExp(`http://${SITE_HOST}:\\d+/newsletter/stop\\?t=\\S+`));
  expect(confirm?.[0], body).toBeTruthy();
  expect(stop?.[0], body).toBeTruthy();

  await page.goto(confirm?.[0] ?? "");
  await page.getByRole("button", { name: text("website.newsletter.confirm_button") }).click();
  await expect(page.getByText(text("website.newsletter.confirmed"))).toBeVisible();
  await page.goto(stop?.[0] ?? "");
  await page.getByRole("button", { name: text("website.newsletter.stop_button") }).click();
  await expect(page.getByText(text("website.newsletter.stopped"))).toBeVisible();
});
