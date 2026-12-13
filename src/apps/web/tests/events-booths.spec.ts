import { expect, test } from "@playwright/test";
import { must, openWalk } from "./web-walk";

// A booth booked one by one (spec 190). A free booth is booked on the public
// page. A second form is not offered once it is held.

test("a visitor books one free booth on the public page", async ({ page }) => {
  const { text, stamp, origin, call } = await openWalk(page);
  const title = `Booth day ${stamp}`;
  const made = await must(
    await call("company_events.create", {
      title,
      startsAt: "2027-06-01T09:30",
      endsAt: "2027-06-01T17:00",
      place: `Hall ${stamp}`,
    }),
    "company_events.create",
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
  const spot = `A1 ${stamp}`;
  await must(
    await call("company_events.add_booth_spot", {
      id: made.id,
      boothType: kind.id,
      name: spot,
    }),
    "company_events.add_booth_spot",
  );

  await page.goto(`${origin}/events/${made.id}/booths`);
  await expect(page.getByRole("heading", { name: text("company_events.booths.title") })).toBeVisible();
  await expect(page.getByText(spot)).toBeVisible();
  await expect(page.getByText(text("company_events.booths.free"))).toBeVisible();
  await page.locator('input[name="name"]').fill(`Ada ${stamp}`);
  await page.locator('input[name="email"]').fill(`ada-${stamp}@example.com`);
  await page.getByRole("button", { name: text("company_events.booths.book") }).click();
  await expect(page.getByText(text("company_events.booths.done"))).toBeVisible();
  await expect(page.getByText(text("company_events.booths.booked"))).toBeVisible();
  await expect(page.locator('input[name="name"]')).toHaveCount(0);
});
