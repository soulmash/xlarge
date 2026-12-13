import { test } from "@playwright/test";
import { sweepEdition } from "./sweep";

// Spec 145, F1. Runs after the other walks (playwright.config.ts): it turns
// every community module on in the one database the walks share.
test("every menu entry and the first row of every list", async ({ page }) => {
  test.setTimeout(1_200_000);
  await sweepEdition(page, "community");
});
