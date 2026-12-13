// The few names the look is made of, beyond the tokens in `index.css` (spec 007).
//
// A menu group's colour and a state's tone are said by the server — a group's
// in `shell.rs`, a state's in the surface that shows it — and drawn here. The
// lists are the catalog's (`ACCENTS` and `TONES` in protocol.ts), so a surface
// cannot name one this file has no classes for.
//
// The classes are written out whole rather than built from the name, because
// Tailwind finds the classes a file uses by reading it: `text-xl-${accent}`
// would be a class nobody generated.

import { ACCENTS, TONES } from "./protocol";

export type Accent = (typeof ACCENTS)[number];
export type Tone = (typeof TONES)[number];

/** A group's colour, as text, as a pale tint behind something, and as a dot. */
export const ACCENT: Record<Accent, { text: string; tint: string; dot: string }> = {
  blue: { text: "text-xl-blue", tint: "bg-xl-blue-tint", dot: "bg-xl-blue" },
  teal: { text: "text-xl-teal", tint: "bg-xl-teal-tint", dot: "bg-xl-teal" },
  rose: { text: "text-xl-rose", tint: "bg-xl-rose-tint", dot: "bg-xl-rose" },
  indigo: { text: "text-xl-indigo", tint: "bg-xl-indigo-tint", dot: "bg-xl-indigo" },
  purple: { text: "text-xl-purple", tint: "bg-xl-purple-tint", dot: "bg-xl-purple" },
  info: { text: "text-xl-info", tint: "bg-xl-info-tint", dot: "bg-xl-info" },
  slate: { text: "text-xl-muted", tint: "bg-xl-field", dot: "bg-xl-faint" },
};

/** A colour the server named, or slate for one this client does not know: an
 *  unknown group still draws, in the quietest colour there is. */
export function accentOf(name: unknown): Accent {
  return (ACCENTS as readonly unknown[]).includes(name) ? (name as Accent) : "slate";
}

/**
 * The tone a surface gives this value, or none.
 *
 * A value the surface does not name is written plainly rather than refused: a
 * priority names only `high` and `urgent`, and a "normal" in a grey badge on
 * every row was noise; a new state added to a module before its screen is
 * updated is still shown, as a word. The keys are the values exactly as they
 * are stored (`in_progress`), which is why the server passes a `tones` table
 * through without turning its keys into camel case.
 */
export function toneOf(tones: unknown, raw: unknown): Tone | undefined {
  if (raw === null || raw === undefined || typeof tones !== "object" || tones === null) {
    return undefined;
  }
  const named = (tones as Record<string, unknown>)[String(raw)];
  return (TONES as readonly unknown[]).includes(named) ? (named as Tone) : undefined;
}
