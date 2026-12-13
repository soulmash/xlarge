// How long the server asked us to wait, and the longest this client will.
//
// A busy server answers 503 (a crowded row, spec 141) or 429 (the general
// limit, spec 023) with a `Retry-After`: seconds, or an HTTP date. The client
// takes the server's number rather than guessing, so the next request arrives
// when the server is ready for it. A date is measured against this machine's
// clock, which may be behind the server's; a number already gone by is no wait.

/** The longest this client waits, whatever the server says. */
export const LONGEST_WAIT_MS = 30_000;

/** How many times one action is sent in all, the first one included. */
export const MOST_TRIES = 3;

/**
 * The wait a `Retry-After` asks for, in milliseconds, capped at
 * `LONGEST_WAIT_MS`; `null` when the header says nothing this client can read.
 */
export function retryAfterMs(value: string | null, now = Date.now()): number | null {
  if (value === null) return null;
  const text = value.trim();
  if (text === "") return null;
  let seconds: number;
  if (/^\d+$/.test(text)) {
    seconds = Number(text);
  } else {
    const at = Date.parse(text);
    if (Number.isNaN(at)) return null;
    seconds = Math.max(0, Math.ceil((at - now) / 1000));
  }
  if (!Number.isFinite(seconds)) return null;
  return Math.min(Math.max(0, seconds) * 1000, LONGEST_WAIT_MS);
}
