/** The operator's legal pages, remembered from the door so a catalog form
 *  can link the privacy notice. Empty until the door says where they are. */

let legalBase = "";

/** Keep an http(s) base and drop anything else, so a form never links nowhere. */
export function rememberLegal(legal: string | null | undefined): void {
  const base = (legal ?? "").trim().replace(/\/+$/, "");
  legalBase = base.startsWith("https://") || base.startsWith("http://") ? base : "";
}

/** The privacy notice, or nothing when the operator named no pages. */
export function privacyNotice(): string {
  return legalBase === "" ? "" : `${legalBase}/privacy/`;
}
