// The token this browser is holding, and nothing else about the person.
//
// The server issued it once and does not know it: what it stores is a digest.
// Here it lives in the browser's own storage so that a reload does not throw
// somebody out, and it is cleared the moment the server says it is no longer
// good. Nothing else about the signed-in person is kept here; the server is
// asked, because a copy in the client is a copy that goes stale.

import { language } from "./i18n";
import { MEDIA_TYPE } from "./protocol";

const KEY = "xlarge.session";

/** Storage that is allowed to be missing: private windows, blocked cookies.
 *  A session lives in this tab only. A reload keeps it; closing the tab ends
 *  the copy on this machine, and another tab does not see it. The token is
 *  still a bearer (ADR 0006, spec 073), so a script running in this tab can
 *  read it; the headers on the door answers are what keep such a script out
 *  (docs/platform-auth.md, "Session token storage"). */
function store(): Storage | null {
  try {
    return window.sessionStorage;
  } catch {
    return null;
  }
}

export function token(): string | null {
  try {
    return store()?.getItem(KEY) ?? null;
  } catch {
    return null;
  }
}

export function setToken(value: string | null): void {
  try {
    if (value === null) store()?.removeItem(KEY);
    else store()?.setItem(KEY, value);
  } catch {
    // A browser that refuses storage still works; the person signs in again
    // after a reload, which is worse but not broken.
  }
}

/** The headers a request carries: A2UI's media type, the token if there is
 *  one, and the language being read, so a screen's own words and its days
 *  are written in that language too. */
export function headers(chosen = language()): Record<string, string> {
  const carried = token();
  const words = { "content-type": MEDIA_TYPE, "x-xl-language": chosen };
  return carried ? { ...words, authorization: `Bearer ${carried}` } : words;
}
