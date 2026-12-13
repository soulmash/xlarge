// One empty state and one skeleton, for every component that draws either
// (spec 213, 2C). Styled in styles/state.css.
//
// EmptyState: a list, a record or a run with nothing in it.
//   words   the sentence, already in the reader's language (ctx.t(...)).
//   icon    optional: an icon name from icons.tsx; "inbox" when left out.
//   action  optional: the screen's first action, already drawn by the caller
//           (a <Render> of the surface's first Button). Nothing when the
//           surface gives none; the client never invents one.
//   <EmptyState words={ctx.t("list.empty")} action={<Render component={first} ctx={ctx} />} />
//
// Skeleton: what stands in while a screen or a list is on its way.
//   rows    how many bars, one under another (at least 1).
//   height  optional: a CSS length for each bar; a list's row (var(--xl-row))
//           when left out, so a compact list waits in compact rows.
//   width   optional: a CSS length for each bar; the whole width when left out.
//   <Skeleton rows={5} />  ·  <Skeleton rows={1} height="2.75rem" width="16rem" />
//
// The skeleton is aria-hidden: whoever holds it marks the region aria-busy.
// It does not move (spec 213: nothing moves for more than 200 ms).

import { For, Show, type JSX } from "@solidjs/web";
import { Icon } from "../icons";

export function EmptyState(props: { words: string; icon?: string; action?: JSX.Element }): JSX.Element {
  return (
    <div class="xl-empty" data-xl-empty="">
      <span class="xl-empty-icon" aria-hidden="true">
        <Icon name={props.icon ?? "inbox"} class="size-5" />
      </span>
      <p class="xl-empty-words">{props.words}</p>
      <Show when={props.action}>
        <div class="xl-empty-action">{props.action}</div>
      </Show>
    </div>
  );
}

export function Skeleton(props: { rows: number; height?: string; width?: string }): JSX.Element {
  const bars = () => Array.from({ length: Math.max(1, Math.floor(props.rows)) }, (_, at) => at);
  return (
    <div class="xl-skeleton-rows" aria-hidden="true" data-xl-skeleton="">
      <For each={bars()}>
        {() => (
          <div
            class="xl-skeleton"
            style={{
              height: props.height ?? "var(--xl-row)",
              width: props.width ?? "100%",
            }}
          />
        )}
      </For>
    </div>
  );
}
