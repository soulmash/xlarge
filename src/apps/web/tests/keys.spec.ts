import { expect, test } from "@playwright/test";
import { DEVELOPER_EMAIL, labels, openEntry, signIn, unique } from "./session";

// API keys (spec 023). Every label comes from the dictionary the server sends.
// That a key follows its person's role, dies with them and is in the chain as
// made with it is proved in the platform's tests; here the owner makes one on
// its screen, is shown it once, and reads the invoices with it through the
// same action API as the screens — then revokes it, and it is nobody.

test("a key is shown once, reads the invoices, and is revoked", async ({ page }) => {
  await signIn(page);
  const text = await labels(page);
  const name = `Accounting ${unique()}`;

  await openEntry(page, text("apikeys.nav.keys"));
  const making = page.locator("form").filter({
    has: page.getByRole("button", { name: text("apikeys.action.add"), exact: true }),
  });
  await making.getByLabel(text("apikeys.field.name"), { exact: true }).fill(name);
  await page.getByRole("combobox", { name: text("apikeys.field.person"), exact: true }).selectOption({ label: DEVELOPER_EMAIL });
  await making.getByRole("button", { name: text("apikeys.action.add"), exact: true }).click();
  const shown = making.locator("output");
  await expect(shown).toContainText("xl_");
  const key = (await shown.textContent())?.trim() ?? "";
  await expect(page.getByRole("row").filter({ hasText: name })).toBeVisible();

  const read = await page.request.post("/api/v1/action", {
    headers: { authorization: `Bearer ${key}` },
    data: { surfaceId: "", action: "invoice.invoices", context: {} },
  });
  expect(read.ok(), await read.text()).toBeTruthy();

  const revoking = page.locator("form").filter({
    has: page.getByRole("button", { name: text("apikeys.action.revoke"), exact: true }),
  });
  await page.getByRole("combobox", { name: text("apikeys.field.name"), exact: true }).selectOption({ label: name });
  await revoking.getByRole("button", { name: text("apikeys.action.revoke"), exact: true }).click();
  // Revoking asks first.
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: text("action.yes_go_ahead"), exact: true })
    .click();
  await expect
    .poll(async () => {
      const refused = await page.request.post("/api/v1/action", {
        headers: { authorization: `Bearer ${key}` },
        data: { surfaceId: "", action: "invoice.invoices", context: {} },
      });
      return refused.status();
    })
    .toBe(401);
});
