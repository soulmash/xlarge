// The short tour (spec 153). At most five steps, the ones the server sent
// for this kind. Skip on the first step ends it. It shows itself once; Help
// opens it again.

import { createEffect, createSignal, onCleanup } from "solid-js";
import { Show, type JSX } from "@solidjs/web";
import { t } from "./i18n";
import { headers, token } from "./session";
import { toServer } from "./door";
import { request } from "./request";
import { workspace } from "./workspace";

export type TourStep = { step: string; screen?: string };

const [forced, setForced] = createSignal(false);
const [dismissed, setDismissed] = createSignal(false);
const [at, setAt] = createSignal(0);

/** Open the tour from Help, whether or not it has been shown. */
export function showTour(): void {
  setAt(0);
  setDismissed(false);
  setForced(true);
}

function steps(): TourStep[] {
  return (workspace()?.tour ?? []).slice(0, 5);
}

function showing(): boolean {
  if (steps().length === 0) return false;
  if (forced()) return !dismissed();
  return workspace()?.tourDue === true && !dismissed();
}

/** Where a step points. A screen step uses the surface id the server sent. */
function anchor(step: TourStep | undefined): string {
  if (!step) return "";
  if (step.screen) return step.screen;
  switch (step.step) {
    case "shell.tour.switch":
      return "switch";
    case "shell.tour.search":
      return "search";
    case "shell.tour.show_all":
      return "show_all";
    case "shell.tour.bubble":
      return "bubble";
    default:
      return "";
  }
}

function mark(name: string): void {
  document.querySelectorAll("[data-tour-current]").forEach((el) => {
    el.removeAttribute("data-tour-current");
  });
  if (name === "") return;
  const found = document.querySelectorAll(`[data-tour="${CSS.escape(name)}"]`);
  const visible = [...found].find((el) => el.getClientRects().length > 0);
  (visible ?? found[0])?.setAttribute("data-tour-current", "true");
}

function remember(): void {
  if (!token()) return;
  void request(toServer("/api/v1/action"), {
    method: "POST",
    headers: headers(),
    body: JSON.stringify({ surfaceId: "", action: "shell.seen_tour", context: {} }),
  }).catch(() => null);
}

function finish(): void {
  setDismissed(true);
  setForced(false);
  setAt(0);
  mark("");
  remember();
}

export function Tour(): JSX.Element {
  createEffect(
    () => (showing() ? anchor(steps()[at()]) : ""),
    (name) => mark(name),
  );
  onCleanup(() => mark(""));

  return (
    <Show when={showing()}>
      <div
        role="dialog"
        aria-label={t("shell.tour.title")}
        class="xl-card fixed inset-x-0 bottom-24 z-50 mx-auto flex w-[min(22rem,calc(100vw-2rem))] flex-col gap-3 p-4"
      >
        <p class="text-sm font-semibold text-xl-navy">{t(steps()[at()]?.step ?? "")}</p>
        <p class="text-xs text-xl-muted">
          {t("shell.tour.step", { at: String(at() + 1), of: String(steps().length) })}
        </p>
        <div class="flex items-center justify-between gap-2">
          <Show when={at() === 0}>
            <button
              type="button"
              class="cursor-pointer text-sm font-semibold text-xl-muted"
              onClick={finish}
            >
              {t("shell.tour.skip")}
            </button>
          </Show>
          <Show
            when={at() < steps().length - 1}
            fallback={
              <button type="button" class="xl-button ms-auto" onClick={finish}>
                {t("shell.tour.done")}
              </button>
            }
          >
            <button type="button" class="xl-button ms-auto" onClick={() => setAt(at() + 1)}>
              {t("shell.tour.next")}
            </button>
          </Show>
        </div>
      </div>
    </Show>
  );
}
