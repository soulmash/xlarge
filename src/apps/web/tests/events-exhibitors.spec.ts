import { expect, test } from "@playwright/test";
import { must, openWalk } from "./web-walk";

// An exhibitor's public page (spec 190): a description, a website link and
// the booth, reached from the event's exhibitor list.

test("a visitor opens an exhibitor page", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const title = `Exhibitor day ${stamp}`;
  const made = await must(
    await call("company_events.create", {
      title,
      startsAt: "2027-06-01T09:30",
      endsAt: "2027-06-01T17:00",
      place: `Hall ${stamp}`,
    }),
    "company_events.create",
  );
  const sponsor = await must(
    await call("company_events.add_sponsor", {
      id: made.id,
      name: `Northwind ${stamp}`,
      level: "Gold",
    }),
    "company_events.add_sponsor",
  );
  const kind = await must(
    await call("company_events.add_booth", {
      id: made.id,
      name: `Shell ${stamp}`,
      priceKurus: 0,
      count: 1,
    }),
    "company_events.add_booth",
  );
  const spot = await must(
    await call("company_events.add_booth_spot", {
      id: made.id,
      boothType: kind.id,
      name: `A1 ${stamp}`,
    }),
    "company_events.add_booth_spot",
  );
  const blurb = `Tools ${stamp}`;
  await must(
    await call("company_events.set_exhibitor", {
      id: made.id,
      sponsor: sponsor.id,
      description: blurb,
      website: "https://northwind.example",
      booth: spot.id,
    }),
    "company_events.set_exhibitor",
  );

  await page.goto(`${origin}/events/${made.id}/exhibitors`);
  await expect(page.getByRole("heading", { name: text("company_events.exhibitors.title") })).toBeVisible();
  await page.getByRole("link", { name: `Northwind ${stamp}` }).click();
  await expect(page.getByRole("heading", { name: `Northwind ${stamp}` })).toBeVisible();
  await expect(page.getByText(blurb)).toBeVisible();
  await expect(page.getByRole("link", { name: text("company_events.exhibitors.website") })).toHaveAttribute(
    "href",
    "https://northwind.example",
  );
  await expect(page.getByText(`A1 ${stamp}`)).toBeVisible();
});
