import { expect, type Locator, type Page } from "@playwright/test";

// What "clear of the corner bubble" means (spec 036), in one place: the page
// is scrolled to its end, the last element is fully in view, the bubble does
// not sit over it, and the corner nearest the bubble takes the click itself.

export function intersects(
  a: { x: number; y: number; width: number; height: number },
  b: { x: number; y: number; width: number; height: number },
): boolean {
  return a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y;
}

/**
 * The element at the bottom of the page's main area.
 *
 * A screen is not one shape: a list ends in a row, a form in a button, a
 * reading screen in a paragraph. The bottom-most element that is drawn is
 * what the bubble would cover first. Every scroll box on the way is taken to
 * its end before the box is read, so the answer is where a person finishing
 * the page would see it.
 */
export async function lastElementInMain(page: Page): Promise<Locator> {
  await page.evaluate(() => {
    const main = document.querySelector("main");
    if (!main) return;
    for (const box of [main, ...main.querySelectorAll<HTMLElement>("*")]) {
      const style = getComputedStyle(box);
      if (/(auto|scroll)/.test(style.overflowY) && box.scrollHeight > box.clientHeight + 1) {
        box.scrollTop = box.scrollHeight;
      }
    }
    main.scrollTop = main.scrollHeight;

    const before = main.querySelector("[data-bubble-last]");
    if (before) before.removeAttribute("data-bubble-last");
    const all = [...main.querySelectorAll("*")];
    let found: Element | null = null;
    let lowest = -Infinity;
    let best = false;
    const across = window.innerWidth;
    for (const element of all) {
      const box = element.getBoundingClientRect();
      if (box.width <= 0 || box.height <= 0) continue;
      // Something scrolled out of sight to the side is not what the corner
      // bubble covers.
      if (box.right <= 0 || box.left >= across) continue;
      const style = getComputedStyle(element);
      if (style.display === "none" || style.visibility === "hidden" || style.opacity === "0") continue;
      // A row, a button, a field or the last piece of text: what a person
      // finishing the page would reach. A wrapper around them is not the last
      // element, and its top may be a thousand pixels up the page.
      const interactive = element.matches(
        "button, a[href], input, select, textarea, tr, [role=row], [role=button], summary",
      );
      if (!interactive && element.children.length > 0) continue;
      const bottom = box.bottom;
      if (bottom > lowest + 0.5 || (Math.abs(bottom - lowest) <= 0.5 && interactive && !best)) {
        found = element;
        lowest = Math.max(bottom, lowest);
        best = interactive;
      }
    }
    found?.setAttribute("data-bubble-last", "");
  });
  const target = page.locator("[data-bubble-last]");
  if ((await target.count()) === 0) throw new Error("the page's main area has no element to read");
  return target;
}

/** Scroll the page to its end and read the element's box against the bubble. */
export async function atTheEndClearOfTheBubble(
  page: Page,
  target: Locator,
  options: { mustScroll?: boolean } = {},
): Promise<void> {
  const bubble = page.locator("[data-tour=bubble]");
  await expect(bubble).toBeVisible();
  const moved = await target.evaluate((element) => {
    let node: HTMLElement | null = element.parentElement;
    while (node) {
      const style = getComputedStyle(node);
      if (/(auto|scroll)/.test(style.overflowY) && node.scrollHeight > node.clientHeight + 1) {
        node.scrollTop = node.scrollHeight;
        return node.scrollTop > 0;
      }
      node = node.parentElement;
    }
    window.scrollTo(0, document.documentElement.scrollHeight);
    return window.scrollY > 0;
  });
  if (options.mustScroll !== false) expect(moved, "the page is long enough to scroll").toBe(true);
  const targetBox = await target.boundingBox();
  const bubbleBox = await bubble.boundingBox();
  const view = page.viewportSize();
  if (!targetBox || !bubbleBox || !view) throw new Error("the last element has no box");
  expect(intersects(targetBox, bubbleBox)).toBe(false);
  expect(targetBox.y).toBeGreaterThanOrEqual(-1);
  expect(targetBox.y + targetBox.height).toBeLessThanOrEqual(view.height + 1);

  // The corner of the element nearest the bubble is the one a person would
  // miss. It has to take the click, not the button in front of it.
  const left = Math.max(targetBox.x, 0);
  const right = Math.min(targetBox.x + targetBox.width, view.width);
  const top = Math.max(targetBox.y, 0);
  const bottom = Math.min(targetBox.y + targetBox.height, view.height);
  expect(right - left).toBeGreaterThan(8);
  expect(bottom - top).toBeGreaterThan(8);
  const covered = await page.evaluate(({ x, y }) => {
    const hit = document.elementFromPoint(x, y);
    return hit?.closest("[data-tour=bubble]") != null;
  }, { x: right - 4, y: top + (bottom - top) / 2 });
  expect(covered).toBe(false);
}
