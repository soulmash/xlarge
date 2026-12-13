// One month of every dated thing a person may see (spec 111), as the
// platform's `calendar.month` answered it.
//
// A grid of weeks, Monday first, on a wide screen, and a list by day on a
// narrow one: the same items, each a button that opens its own screen about
// its id. A filter by what the items are, the month before and after (the
// screen read again for that month), and a line for each module that could
// not be read — the rest of the month is shown whole. Nothing here is worked
// out but where a day falls in its week; the days are the server's, in the
// workspace's timezone.

import { createMemo, createSignal } from "solid-js";
import { For, Show, type JSX } from "@solidjs/web";
import { atPath, type Component } from "./protocol";
import { Icon } from "./icons";
import { language } from "./i18n";
import type { RenderContext } from "./renderer";

type Item = {
  id: string;
  day: string;
  time?: string | null;
  title: string;
  screen: string;
  tone?: string | null;
  module: string;
  label: string;
};
type Source = { module: string; label: string; count: number };
type Missing = { module: string; label: string; code: string };
type Month = {
  month: string;
  first: string;
  last: string;
  previous: string;
  next: string;
  items: Item[];
  sources: Source[];
  missing: Missing[];
};

const TONES = ["neutral", "info", "success", "warning", "danger"];

/** The last day of a month, `2026-02` → `2026-02-28`. */
function lastOf(month: string): string {
  const [year, number] = month.split("-").map(Number);
  const days = new Date(Date.UTC(year ?? 1970, number ?? 1, 0)).getUTCDate();
  return `${month}-${String(days).padStart(2, "0")}`;
}

/** A day as a date at noon UTC, which no timezone moves to another day. */
function dateOf(day: string): Date {
  return new Date(`${day}T12:00:00Z`);
}

export function MonthCalendar(props: { component: Component; ctx: RenderContext }): JSX.Element {
  const p = () => props.component.properties ?? {};
  const month = () => {
    const path = p().month;
    const read = typeof path === "string" ? atPath(props.ctx.model(), path) : undefined;
    return (read ?? null) as Month | null;
  };
  const [only, setOnly] = createSignal("");
  const items = createMemo(() => (month()?.items ?? []).filter((item) => !only() || item.module === only()));
  const byDay = createMemo(() => {
    const days = new Map<string, Item[]>();
    for (const item of items()) days.set(item.day, [...(days.get(item.day) ?? []), item]);
    return days;
  });
  // The weeks the month's days fall in, Monday first, a day outside the
  // month left empty.
  const weeks = createMemo(() => {
    const shown = month();
    if (!shown) return [] as (string | null)[][];
    const first = dateOf(shown.first);
    const last = dateOf(shown.last).getUTCDate();
    const lead = (first.getUTCDay() + 6) % 7;
    const cells: (string | null)[] = Array.from({ length: lead }, () => null);
    for (let day = 1; day <= last; day += 1) cells.push(`${shown.month}-${String(day).padStart(2, "0")}`);
    while (cells.length % 7 !== 0) cells.push(null);
    const rows: (string | null)[][] = [];
    for (let at = 0; at < cells.length; at += 7) rows.push(cells.slice(at, at + 7));
    return rows;
  });
  const weekdays = createMemo(() => {
    const named = new Intl.DateTimeFormat(language(), { weekday: "short", timeZone: "UTC" });
    // 2026-10-12 is a Monday.
    return Array.from({ length: 7 }, (_, at) => named.format(dateOf(`2026-10-${String(12 + at)}`)));
  });
  const title = () => {
    const shown = month();
    if (!shown) return "";
    return new Intl.DateTimeFormat(language(), { month: "long", year: "numeric", timeZone: "UTC" }).format(
      dateOf(shown.first),
    );
  };
  const dayName = (day: string) =>
    new Intl.DateTimeFormat(language(), { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" }).format(
      dateOf(day),
    );
  // What a reader hears beside an appointment: the day it is on, the year
  // told too, so two months of the same list never sound alike.
  const dayWithYear = (day: string) =>
    new Intl.DateTimeFormat(language(), {
      weekday: "long",
      day: "numeric",
      month: "long",
      year: "numeric",
      timeZone: "UTC",
    }).format(dateOf(day));
  const go = (to: string | undefined) => {
    if (!to) return;
    props.ctx.dispatch(`screen:${String(p().screen)}`, { period: "between", from: `${to}-01`, to: lastOf(to) });
  };
  const open = (item: Item) => props.ctx.dispatch(item.screen, { id: item.id });
  const chip = (item: Item) => {
    const tone = TONES.includes(String(item.tone)) ? String(item.tone) : "neutral";
    return `xl-badge xl-tone-${tone} w-full justify-start truncate text-start`;
  };
  const one = (item: Item) => (
    <button
      type="button"
      class={chip(item)}
      aria-label={`${dayWithYear(item.day)}${item.time ? ` ${item.time}` : ""} ${item.title}`}
      title={`${props.ctx.t(item.label)}: ${item.title}`}
      onClick={() => open(item)}
    >
      <Show when={item.time}>{(time) => <span class="tabular-nums">{time()}</span>}</Show>
      <span class="truncate">{item.title}</span>
    </button>
  );

  return (
    <div class="flex flex-col gap-4">
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex items-center gap-2">
          <button
            type="button"
            class="xl-icon-button"
            aria-label={props.ctx.t("calendar.action.previous")}
            onClick={() => go(month()?.previous)}
          >
            <Icon name="chevron-right" class="size-4 rotate-180 rtl:-scale-x-100" />
          </button>
          <h2 class="min-w-40 text-center text-lg font-semibold text-xl-navy capitalize">{title()}</h2>
          <button
            type="button"
            class="xl-icon-button"
            aria-label={props.ctx.t("calendar.action.next")}
            onClick={() => go(month()?.next)}
          >
            <Icon name="chevron-right" class="size-4 rtl:-scale-x-100" />
          </button>
        </div>
        <label class="flex items-center gap-2 text-sm text-xl-muted">
          <span>{props.ctx.t("calendar.field.showing")}</span>
          <select class="xl-input w-auto" value={only()} onChange={(event) => setOnly(event.currentTarget.value)}>
            <option value="">{props.ctx.t("calendar.everything")}</option>
            <For each={month()?.sources ?? []}>
              {(source) => (
                <option value={source.module}>
                  {props.ctx.t(source.label)} ({source.count})
                </option>
              )}
            </For>
          </select>
        </label>
      </div>
      <For each={month()?.missing ?? []}>
        {(missing) => (
          <p role="status" class="rounded-lg bg-xl-warning-tint px-3 py-2 text-sm text-xl-warning">
            {props.ctx.t("calendar.could_not_read", { what: props.ctx.t(missing.label) })}
          </p>
        )}
      </For>
      {/* A grid of weeks where there is room for seven days side by side. */}
      <div class="hidden md:block">
        <div class="grid grid-cols-7 gap-px overflow-hidden rounded-lg border border-xl-stroke bg-xl-stroke">
          <For each={weekdays()}>
            {(name) => (
              <div class="bg-xl-field px-2 py-1 text-xs font-semibold tracking-wide text-xl-faint uppercase">{name}</div>
            )}
          </For>
          <For each={weeks().flat()}>
            {(day) => (
              <div class="flex min-h-24 flex-col gap-1 bg-xl-card p-1.5">
                <Show when={day}>
                  {(shown) => (
                    <>
                      <span class="text-xs font-semibold text-xl-muted tabular-nums">{Number(shown().slice(8))}</span>
                      <For each={byDay().get(shown()) ?? []}>{(item) => one(item)}</For>
                    </>
                  )}
                </Show>
              </div>
            )}
          </For>
        </div>
      </div>
      {/* A list by day where there is not. */}
      <ol class="flex flex-col gap-3 md:hidden">
        <For each={[...byDay().entries()]}>
          {([day, onIt]) => (
            <li class="flex flex-col gap-1.5">
              <h3 class="text-sm font-semibold text-xl-navy">{dayName(day)}</h3>
              <For each={onIt}>{(item) => one(item)}</For>
            </li>
          )}
        </For>
        <Show when={byDay().size === 0}>
          <li class="text-sm text-xl-muted">{props.ctx.t("calendar.nothing")}</li>
        </Show>
      </ol>
    </div>
  );
}
