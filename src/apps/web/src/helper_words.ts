// Labels on the model's words (spec 148): a raw reference is replaced by
// what the server resolved, and a label that arrives after the words still
// replaces the code. The read lives in a memo because a For callback is an
// owner, not a tracking scope.

import { createMemo, type Accessor } from "solid-js";

/** What a reference in the model's words stands for, resolved by the server
 *  for the person's screen; never sent back to the model (spec 148, test 3). */
export type ReferenceLabel =
  | { kind: "resultSet"; title: string; count: number }
  | { kind: "record"; name: string }
  | { kind: "value"; value: string }
  | { kind: "answer"; action: string; count: number };

export const REFERENCE = /(@(?:r|n|p)\d+|@[a-z0-9]{6}\.\d+)/g;

/** The label for one part of the model's words, tracking `labels` so a
 *  resolution that lands after the words still replaces the raw code. */
export function wordLabel(
  part: string,
  labels: Accessor<Record<string, ReferenceLabel> | null | undefined>,
): Accessor<ReferenceLabel | undefined> {
  return createMemo(() => labels()?.[part]);
}
