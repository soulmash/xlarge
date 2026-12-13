// Three panels and the guide bar (spec 150, parts C and D).
//
// At `lg` and up the panels sit side by side. Below that they are tabs, so a
// phone still has every name. Close, earlier and later are buttons. A guide
// is one screen, the sentence, and Next and Back. Next does not ask the model.

import { For, type JSX } from "@solidjs/web";
import type { Component } from "./protocol";
import type { OpenedScreen } from "./helper";
import { t } from "./i18n";

/** The dialog a highlighted field sits in, so the field can be seen. The
 *  highlight itself is not opened when it is the dialog: the ring is the
 *  button, and the guide does not press it. */
export function ancestorDialog(components: Component[], highlight: string): string | null {
  const byId = new Map(components.map((component) => [component.id, component]));
  let parent = byId.get(highlight)?.properties?.parent;
  const seen = new Set<string>();
  while (typeof parent === "string" && !seen.has(parent)) {
    seen.add(parent);
    const component = byId.get(parent);
    if (!component) return null;
    if (component.properties?.dialog === true) return component.id;
    parent = component.properties?.parent;
  }
  return null;
}

/** The panels one open drew. `views` are the three quiet surfaces, in slot
 *  order, already asked to show that panel's screen. */
export function Panels(props: {
  panels: OpenedScreen[];
  views: (() => JSX.Element)[];
  tab: number;
  onTab: (index: number) => void;
  onClose: (index: number) => void;
  onEarlier: (index: number) => void;
  onLater: (index: number) => void;
}): JSX.Element {
  return (
    <div data-open-panels="true" class="flex flex-col gap-3 lg:flex-row">
      <div class="flex flex-wrap gap-2 lg:hidden" role="tablist">
        <For each={props.panels}>
          {(panel, index) => (
            <button
              type="button"
              role="tab"
              data-panel-tab={String(index())}
              aria-selected={props.tab === index() ? "true" : "false"}
              class={props.tab === index() ? "xl-button" : "xl-button opacity-70"}
              onClick={() => props.onTab(index())}
            >
              {t(panel.label)}
            </button>
          )}
        </For>
      </div>
      <For each={props.panels}>
        {(panel, index) => (
          <section
            data-panel={String(index())}
            class={`min-w-0 flex-1 ${props.tab === index() ? "block" : "hidden"} lg:block`}
          >
            <div class="mb-2 flex flex-wrap items-center gap-2">
              <span class="min-w-0 flex-1 text-sm font-semibold text-xl-navy">{t(panel.label)}</span>
              <button
                type="button"
                class="xl-button"
                data-panel-earlier={String(index())}
                disabled={index() === 0}
                onClick={() => props.onEarlier(index())}
              >
                {t("helper.panel_earlier")}
              </button>
              <button
                type="button"
                class="xl-button"
                data-panel-later={String(index())}
                disabled={index() === props.panels.length - 1}
                onClick={() => props.onLater(index())}
              >
                {t("helper.panel_later")}
              </button>
              <button
                type="button"
                class="xl-button"
                data-panel-close={String(index())}
                onClick={() => props.onClose(index())}
              >
                {t("helper.panel_close")}
              </button>
            </div>
            {props.views[index()]?.()}
          </section>
        )}
      </For>
    </div>
  );
}

/** Next and Back for a guide. Neither asks the model. */
export function GuideBar(props: {
  step: string;
  sentence: string;
  wait: string | null;
  replaced: string | null;
  canBack: boolean;
  canNext: boolean;
  onBack: () => void;
  onNext: () => void;
}): JSX.Element {
  // Above a dialog's veil (z-50), so Next stays pressable while the step's
  // dialog is open. The veil would otherwise take the click and close it.
  return (
    <div
      class="relative z-[60] mb-3 flex flex-col gap-2 rounded-xl border border-xl-stroke bg-xl-card px-3 py-2 text-sm text-xl-navy"
      data-guide-step={props.step}
    >
      <p>{t(props.sentence)}</p>
      {props.wait ? <p>{props.wait}</p> : null}
      {props.replaced ? <p>{props.replaced}</p> : null}
      <div class="flex flex-wrap gap-2">
        <button
          type="button"
          class="xl-button"
          data-guide-back="true"
          disabled={!props.canBack}
          onClick={() => props.onBack()}
        >
          {t("helper.guide_back")}
        </button>
        <button
          type="button"
          class="xl-button"
          data-guide-next="true"
          disabled={!props.canNext}
          onClick={() => props.onNext()}
        >
          {t("helper.guide_next")}
        </button>
      </div>
    </div>
  );
}
