// What the company select shows after a switch.
//
// The select moves to the company the person chose, then the write is asked.
// A refusal puts it back. A throw — the response never arrived — used to leave
// the select on the new company while the session was still the old one.

export type SwitchOutcome = { current: string; switched: boolean };

/** The company the select should show, and whether the screen is read again. */
export async function switchedCompany(
  company: string,
  before: string,
  send: () => Promise<{ ok: boolean }>,
): Promise<SwitchOutcome> {
  if (company === "" || company === before) return { current: before, switched: false };
  try {
    const response = await send();
    if (!response.ok) return { current: before, switched: false };
    return { current: company, switched: true };
  } catch {
    return { current: before, switched: false };
  }
}
