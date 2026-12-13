import { expect, test } from "@playwright/test";
import { LONGEST_WAIT_MS, MOST_TRIES, retryAfterMs } from "../src/retry";

// A busy server says how long to wait (spec 141): seconds, or an HTTP date.
// The client takes its number, and never waits longer than half a minute.

test("Retry-After is read as seconds or as an HTTP date", () => {
  const now = Date.UTC(2026, 9, 31, 12, 0, 0);
  expect(retryAfterMs("2", now)).toBe(2_000);
  expect(retryAfterMs(" 0 ", now)).toBe(0);
  expect(retryAfterMs(new Date(now + 7_000).toUTCString(), now)).toBe(7_000);
  // A date already gone by is no wait, never a negative one.
  expect(retryAfterMs(new Date(now - 7_000).toUTCString(), now)).toBe(0);
  expect(retryAfterMs("soon", now)).toBeNull();
  expect(retryAfterMs(null, now)).toBeNull();
});

test("the wait is capped at thirty seconds and an action gets three tries", () => {
  const now = Date.UTC(2026, 9, 31, 12, 0, 0);
  expect(LONGEST_WAIT_MS).toBe(30_000);
  expect(MOST_TRIES).toBe(3);
  expect(retryAfterMs("31", now)).toBe(LONGEST_WAIT_MS);
  expect(retryAfterMs("9999", now)).toBe(LONGEST_WAIT_MS);
  expect(retryAfterMs(new Date(now + 120_000).toUTCString(), now)).toBe(LONGEST_WAIT_MS);
});
