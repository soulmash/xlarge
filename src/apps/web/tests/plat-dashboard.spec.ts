import { expect, test, type Page } from "@playwright/test";
import { labels, openEntry, signIn, unique } from "./session";

// A dashboard built by a person (spec 178). One card asks the books for an
// account's balance through BALANCE(...); the tile shows whole kuruş as the
// workspace's money. The account is this walk's own, so another walk's
// entries cannot move the figure.

async function call(
  page: Page,
  token: string,
  action: string,
  context: Record<string, unknown>,
): Promise<Record<string, unknown>> {
  const response = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${token}` },
    data: { surfaceId: "", action, context },
  });
  expect(response.ok(), `${action}: ${await response.text()}`).toBeTruthy();
  return response.json();
}

test("a dashboard tile shows an account's balance from BALANCE", async ({ page }) => {
  test.setTimeout(90_000);
  const token = await signIn(page);
  const text = await labels(page);
  const stamp = unique();
  const code = `999.${stamp.slice(-6).padStart(6, "0")}`;

  await call(page, token, "accounting.add_account", {
    code,
    name: `Walk account ${stamp}`,
    kind: "asset",
  });
  await call(page, token, "accounting.add_simple_entry", {
    description: `Walk balance ${stamp}`,
    debitAccount: code,
    creditAccount: "500",
    amount: "250",
  });

  const formula = `BALANCE("${code}", "2020-01-01", "2030-12-31")`;
  const saved = await call(page, token, "dashboards.save", {
    name: `Walk board ${stamp}`,
    cards: [
      {
        kind: "formula",
        title: `Walk balance ${stamp}`,
        action: "",
        measure: "count",
        formula,
      },
    ],
  });
  const shown = await call(page, token, "dashboards.show", { id: saved.id });
  const cards = shown.cards as Array<{ kind: string; value?: unknown; unknown?: boolean; format?: string }>;
  expect(cards).toHaveLength(1);
  const card = cards[0];
  expect(card?.kind).toBe("formula");
  expect(card?.unknown).toBe(false);
  expect(card?.format).toBe("money");
  expect(card?.value).toBe(25000);

  // The tile on the screen the person opens shows the same figure.
  await openEntry(page, text("dashboards.nav"));
  await expect(page.getByRole("heading", { name: text("dashboards.title") }).first()).toBeVisible();
  await page.getByRole("row").filter({ hasText: `Walk board ${stamp}` }).first().click();
  await expect(page.getByText(`Walk balance ${stamp}`).first()).toBeVisible();
  await expect(page.getByText(/250,00/).first()).toBeVisible();
});
