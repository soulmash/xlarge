// A number worth looking at on its own, as a tile, and its change against the
// period before (spec 038). Moved out of renderer.tsx (spec 213, 3A).
//
// Spec 213, 3A: a tile is an icon chip in its accent, the label, the figure in
// the type scale's 30 px with tabular figures, and its change as an arrow in
// the success or the danger tone. A count of nought says so in words. How wide
// a tile is on the twelve-column grid is decided here too, from what the
// surface already holds; the grid itself is drawn by `Blocks` in renderer.tsx
// and styled in styles/dashboard.css.

import { Show, type JSX } from "@solidjs/web";
import { Icon } from "../icons";
import { ACCENT, accentOf } from "../look";
import { count } from "../workspace";
import { type Component } from "../protocol";
import { type Props, type RenderContext, value, shown } from "../renderer";
import "../styles/dashboard.css";

/** A tile's width in twelfths of a wide screen (spec 213, 3A). */
const QUARTER = 3;
const THIRD = 4;
const HALF = 6;
const WHOLE = 12;

/** The width a component asks for itself: an optional whole `span` from 1 to
 *  12 (spec 213, 3C, question 4). Anything else is not asked, and the width
 *  rule below decides. */
function askedSpan(properties: Record<string, unknown> | undefined): number | undefined {
  const asked = properties?.span;
  return typeof asked === "number" && Number.isInteger(asked) && asked >= 1 && asked <= WHOLE ? asked : undefined;
}

/** Whether anything under this component is a tile: a number or a chart. A card
 *  that holds one draws what it holds on the page, never a card around cards. */
function holdsTiles(id: string, childrenOf: (id: string) => Component[]): boolean {
  return childrenOf(id).some(
    (child) =>
      child.componentType === "Metric" ||
      child.componentType === "Chart" ||
      ((child.componentType === "Card" || child.componentType === "Columns") && holdsTiles(child.id, childrenOf)),
  );
}

/** A "needs attention" block: a titled card that holds one short list and the
 *  button that opens the whole of it, and nothing else. */
function needsAttention(component: Component, childrenOf: (id: string) => Component[]): boolean {
  if (component.componentType !== "Card" || !component.properties?.title) return false;
  const kids = childrenOf(component.id);
  const lists = kids.filter((child) => child.componentType === "Table");
  const links = kids.filter(
    (child) => child.componentType === "Button" && String(child.properties?.action ?? "").startsWith("screen:"),
  );
  return lists.length === 1 && links.length >= 1 && lists.length + links.length === kids.length;
}

/** How many of the twelve columns a block takes from 1024 px (spec 213, 3A):
 *  what the component asks, or else a number or a sparkline a quarter, a donut
 *  a third, a line or bars and a "needs attention" list a half, and the rest
 *  the whole width. Between 640 and 1024 px a quarter or a third is a half and
 *  a half is the whole; a phone has one column. */
function tileSpan(component: Component, childrenOf: (id: string) => Component[]): { wide: number; middle: number } {
  const wide = askedSpan(component.properties) ?? spanByKind(component, childrenOf);
  return { wide, middle: wide <= THIRD ? HALF : WHOLE };
}

function spanByKind(component: Component, childrenOf: (id: string) => Component[]): number {
  switch (component.componentType) {
    case "Metric":
      return QUARTER;
    case "Chart": {
      const kind = component.properties?.kind;
      if (kind === "sparkline") return QUARTER;
      if (kind === "donut") return THIRD;
      return HALF;
    }
    case "Card":
      return needsAttention(component, childrenOf) ? HALF : WHOLE;
    default:
      return WHOLE;
  }
}

/** The formats whose nought is "none": a count of things. A sum of money of
 *  nought is a figure, and is shown as one. */
const COUNTED = new Set(["number", "count"]);

/** Whether a tile's value is a count of nought. */
function isNought(raw: unknown, format: string): boolean {
  if (!COUNTED.has(format)) return false;
  const number = typeof raw === "string" && raw.trim() !== "" ? Number(raw) : raw;
  return number === 0;
}

function Metric(props: Props): JSX.Element {
  const p = () => props.component.properties ?? {};
  // A number worth looking at on its own, as a tile: its icon in its
  // colour when the screen gives it one.
  const accent = () => ACCENT[accentOf(p().accent)];
  const raw = () => value(p().value, props.ctx);
  const format = () => String(p().format ?? "text");
  return (
    <div class="xl-card xl-tile" data-xl-tile="">
      <div class="xl-tile-head">
        <Show when={p().icon}>
          <span class={`xl-tile-chip ${accent().tint} ${accent().text}`}>
            <Icon name={p().icon} class="size-5" />
          </span>
        </Show>
        <p class="xl-tile-label">{props.ctx.t(String(p().label))}</p>
      </div>
      {/* A count of nought is said in words, not drawn as a large 0 (spec 213,
          3A): the dictionary's word for an empty list. */}
      <Show
        when={!isNought(raw(), format())}
        fallback={
          <p class="xl-tile-none" data-xl-tile-none="">
            {props.ctx.t("list.empty")}
          </p>
        }
      >
        <p class="xl-tile-figure">
          {/* Nothing to show is a dash, not an empty tile: an average of
              no samples is not nought (spec 038). */}
          {shown(raw(), format(), p().currency) || "—"}
        </p>
      </Show>
      <Change at={p().change} better={p().better} ctx={props.ctx} />
      <Show when={p().hint}>
        <p class="xl-tile-hint">{props.ctx.t(String(p().hint))}</p>
      </Show>
    </div>
  );
}

/** A change's direction: which way it went, or that it did not move. */
type Direction = "up" | "down" | "flat";

function directionOf(change: number): Direction {
  return change > 0 ? "up" : change < 0 ? "down" : "flat";
}

/** The tone of a change: green where that way is good, red where it is bad,
 *  grey where the screen says neither. The screen's `better` decides; the
 *  client never guesses which way is good. */
function changeTone(direction: Direction, better: unknown): string {
  if (direction === "flat" || (better !== "up" && better !== "down")) return "text-xl-muted";
  return (direction === "up") === (better === "up") ? "text-xl-success" : "text-xl-danger";
}

/** The sign a change is named with: a plus or a minus sign (U+2212, which a
 *  screen reader says as "minus"), nothing for no change. */
const SIGN: Record<Direction, string> = { up: "+", down: "−", flat: "" };

/** A metric's change against the period of the same length just before
 *  (spec 038): ▲ or ▼ and the percentage, green where that way is good, red
 *  where it is bad, grey where the screen says neither. Nothing when there is
 *  no number to compare with. The arrow and its figure are one picture whose
 *  name is the change with its sign, so a screen reader hears the direction
 *  ("+12%", "−8%") and not a shape. */
function Change(props: { at: unknown; better: unknown; ctx: RenderContext }): JSX.Element {
  const change = () => {
    const raw = value(props.at, props.ctx);
    const number = typeof raw === "string" ? Number(raw) : raw;
    return typeof number === "number" && Number.isFinite(number) ? number : null;
  };
  const rounded = () => Math.round(change() ?? 0);
  const direction = () => directionOf(rounded());
  const figure = () => `${count(Math.abs(rounded()))}%`;
  return (
    <Show when={change() !== null}>
      <p class={`xl-tile-change tabular-nums ${changeTone(direction(), props.better)}`} data-xl-change={direction()}>
        <span role="img" class="xl-tile-arrow" aria-label={`${SIGN[direction()]}${figure()}`}>
          {direction() === "up" ? "▲ " : direction() === "down" ? "▼ " : ""}
          {figure()}
        </span>{" "}
        <span class="xl-tile-against">{props.ctx.t("chart.against_before")}</span>
      </p>
    </Show>
  );
}

export { Metric, Change, holdsTiles, needsAttention, tileSpan, isNought };
