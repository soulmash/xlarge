// A state, drawn as a badge. Moved out of renderer.tsx (spec 213, 1D).

import { type JSX } from "@solidjs/web";
import { type Tone } from "../look";

/** A state, drawn as a badge rather than a word. */
export function Badge(props: { tone: Tone; children: JSX.Element }): JSX.Element {
  return <span class={`xl-badge xl-tone-${props.tone}`}>{props.children}</span>;
}

