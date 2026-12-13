import { expect, test } from "@playwright/test";
import {
  badgeText,
  enqueue,
  memoryStore,
  offlineSpec,
  replay,
  waitingPhrase,
  type FlushBody,
} from "../src/pos-queue";

// The till keeps selling while the door is down. Two sales wait, go through
// in the order they were queued, and a second replay sends nothing.

test("two queued sales replay in order and a second replay sends nothing", async () => {
  const store = memoryStore();
  const first = await enqueue(store, {
    till: "till-1",
    lines: [{ product: "PAPER", qty: "1" }],
    cash: "120.00",
  });
  const second = await enqueue(store, {
    till: "till-1",
    lines: [{ product: "PAPER", qty: "2" }],
    cash: "240.00",
  });
  expect(first.seq).toBe(1);
  expect(second.seq).toBe(2);
  expect(first.key).toMatch(/^[0-9a-f]{32}$/);
  expect(first.key).not.toBe(second.key);
  expect(first.localCode).toBe("L-1");
  expect(second.localCode).toBe("L-2");
  expect(waitingPhrase(1)).toBe("1 sales waiting");
  expect(waitingPhrase(2)).toBe("2 sales waiting");
  expect(badgeText(2, (n) => `${n} sales waiting`)).toBe("2 sales waiting");
  expect(badgeText(0, (n) => `${n} sales waiting`)).toBeNull();

  const sent: FlushBody[] = [];
  const count = await replay(store, async (body) => {
    sent.push(body);
    return true;
  });
  expect(count).toBe(2);
  expect(sent).toHaveLength(1);
  expect(sent[0]?.till).toBe("till-1");
  expect(sent[0]?.sales.map((sale) => sale.key)).toEqual([first.key, second.key]);
  expect(sent[0]?.sales[0]?.cash).toBe("120.00");
  expect(await store.list()).toEqual([]);

  let again = 0;
  const secondPass = await replay(store, async () => {
    again += 1;
    return true;
  });
  expect(secondPass).toBe(0);
  expect(again).toBe(0);
});

test("a failed send leaves the sales and a later success delivers each once", async () => {
  const store = memoryStore();
  await enqueue(store, {
    till: "till-1",
    lines: [{ product: "PAPER", qty: "1" }],
    cash: "120.00",
  });
  await enqueue(store, {
    till: "till-1",
    lines: [{ product: "PAPER", qty: "1" }],
    cash: "120.00",
  });
  const failed = await replay(store, async () => false);
  expect(failed).toBe(0);
  const waiting = await store.list();
  expect(waiting).toHaveLength(2);
  const keys = waiting.map((row) => row.key);

  const delivered: string[] = [];
  const accepted = await replay(store, async (body) => {
    for (const sale of body.sales) delivered.push(sale.key);
    return true;
  });
  expect(accepted).toBe(2);
  expect(delivered).toEqual(keys);
  expect(await store.list()).toEqual([]);
});

test("a till screen names the flush and the badge, and another screen does not", () => {
  const spec = offlineSpec([
    {
      id: "offline_queue",
      properties: {
        action: "pos.flush_offline",
        label: "pos.offline.waiting",
        away: "pos.offline.away",
        queue: "pos.action.queue_sale",
        till: "pos.field.till",
        product: "pos.field.product",
        qty: "pos.field.qty",
        cash: "pos.field.cash",
        add: "pos.action.add_line",
      },
    },
  ]);
  expect(spec?.action).toBe("pos.flush_offline");
  expect(spec?.waiting).toBe("pos.offline.waiting");
  expect(badgeText(3, (n) => `${n} sales waiting`)).toBe("3 sales waiting");
  expect(offlineSpec([])).toBeNull();
});

test("two tills stay ordered within themselves and a failure stops later tills", async () => {
  const store = memoryStore();
  const first = await enqueue(store, {
    till: "a",
    lines: [{ product: "PAPER", qty: "1" }],
    cash: "1.00",
  });
  await enqueue(store, {
    till: "b",
    lines: [{ product: "PAPER", qty: "1" }],
    cash: "1.00",
  });
  const third = await enqueue(store, {
    till: "a",
    lines: [{ product: "INK", qty: "1" }],
    cash: "1.00",
  });
  const sent: FlushBody[] = [];
  const count = await replay(store, async (body) => {
    sent.push(body);
    return body.till === "a";
  });
  expect(count).toBe(2);
  expect(sent.map((body) => body.till)).toEqual(["a", "b"]);
  expect(sent[0]?.sales.map((sale) => sale.key)).toEqual([first.key, third.key]);
  const left = await store.list();
  expect(left.map((row) => row.till)).toEqual(["b"]);
});
