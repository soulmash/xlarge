// What a person made of the menu (spec 007, spec 153).
//
// Folded groups and the folded panel stay in this browser. Stars follow the person: the server
// keeps them, and the first sign-in copies this browser's list once, when
// the person has no row yet. A browser that refuses storage still has a menu.

import { createSignal } from "solid-js";
import { headers, token } from "./session";
import { toServer } from "./door";
import { request } from "./request";

const FOLDED = "xlarge.folded";
const FAVOURITES = "xlarge.favourites";
/** Whether the panel beside the rail is folded away (spec 213). */
const PANEL = "xlarge.menu_panel";

/** A surface id, as the menu names a screen. */
function bare(screen: string): string {
  return screen.startsWith("screen:") ? screen.slice("screen:".length) : screen;
}

/** A menu screen, as the navigation entry names it. */
function named(screen: string): string {
  return screen.startsWith("screen:") ? screen : `screen:${screen}`;
}

function read(key: string): string[] {
  try {
    const kept: unknown = JSON.parse(window.localStorage.getItem(key) ?? "[]");
    return Array.isArray(kept) ? kept.filter((item): item is string => typeof item === "string") : [];
  } catch {
    return [];
  }
}

function write(key: string, list: string[]): void {
  try {
    window.localStorage.setItem(key, JSON.stringify(list));
  } catch {
    // Kept for this page only.
  }
}

function readPanel(): boolean {
  try {
    return window.localStorage.getItem(PANEL) === "folded";
  } catch {
    return false;
  }
}

const [folded, setFolded] = createSignal<string[]>(read(FOLDED));
const [favourites, setFavourites] = createSignal<string[]>(read(FAVOURITES));
const [panelFolded, setPanelFolded] = createSignal<boolean>(readPanel());
export { favourites, folded, panelFolded };

// This page already copied the browser's list onto a person who had no row.
let taken = false;

/**
 * Put the person's stars on the menu before the shell is shown.
 *
 * A row on the server wins. No row yet, and this browser has a list: copy it
 * once, onto the answer about to be shown, and send it. Called in the same
 * turn as the shell is stored, so the menu does not paint the old list first.
 */
export function applyStars(body: { stars?: string[]; starsKept?: boolean }): void {
  if (body.starsKept) {
    taken = true;
    setFavourites((body.stars ?? []).map(named));
    return;
  }
  const local = read(FAVOURITES);
  if (local.length === 0 || taken) return;
  taken = true;
  const screens: string[] = [];
  for (const screen of local) {
    const name = bare(screen);
    if (!screens.includes(name)) screens.push(name);
  }
  body.stars = screens;
  body.starsKept = true;
  setFavourites(local);
  void send(local);
}

/** Tell the server the list. A failure changes nothing on the screen. */
function send(list: string[]): void {
  if (!token()) return;
  const screens: string[] = [];
  for (const screen of list) {
    const name = bare(screen);
    if (!screens.includes(name)) screens.push(name);
  }
  void request(toServer("/api/v1/action"), {
    method: "POST",
    headers: headers(),
    body: JSON.stringify({ surfaceId: "", action: "shell.set_stars", context: { screens } }),
  }).catch(() => null);
}

/** Fold a group away, or open it again. */
export function toggleFolded(group: string): void {
  const next = folded().includes(group)
    ? folded().filter((kept) => kept !== group)
    : [...folded(), group];
  setFolded(next);
  write(FOLDED, next);
}

/** Fold the panel beside the rail away, or keep it open again. */
export function togglePanel(): void {
  const next = !panelFolded();
  setPanelFolded(next);
  try {
    if (next) window.localStorage.setItem(PANEL, "folded");
    else window.localStorage.removeItem(PANEL);
  } catch {
    // Kept for this page only.
  }
}

/** Star a screen, or take its star away. The newest star is last. */
export function toggleFavourite(screen: string): void {
  const next = favourites().includes(screen)
    ? favourites().filter((kept) => kept !== screen)
    : [...favourites(), screen];
  setFavourites(next);
  write(FAVOURITES, next);
  void send(next);
}
