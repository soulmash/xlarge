// Money a chart prints.
//
// The caption is the kuruş string. A float is only the bar's height: past
// 2^53 the integer is no longer exact, and the caption would round.

/** Whole kuruş, as the major-unit string `money` already formats. */
export function fromKurus(raw: unknown): string {
  const text = String(raw ?? "0").trim();
  if (!/^-?\d+$/.test(text)) return "0.00";
  const negative = text.startsWith("-");
  const digits = negative ? text.slice(1) : text;
  const padded = digits.padStart(3, "0");
  return `${negative ? "-" : ""}${padded.slice(0, -2)}.${padded.slice(-2)}`;
}

/** One chart point. `caption` is what a person reads. `value` is only the height. */
export type MoneyPoint = { label: string; value: number; caption: string };

export function moneyChartPoints(raw: unknown): MoneyPoint[] {
  const points = Array.isArray(raw) ? raw : [];
  return points.flatMap((point) => {
    const one = (point ?? {}) as Record<string, unknown>;
    const caption = fromKurus(one.value);
    const height = Number(caption);
    if (!Number.isFinite(height)) return [];
    return [{ label: String(one.label ?? ""), value: height, caption }];
  });
}

/** A bar's label, from the value as it arrived, and its height from a float. */
export function barFigure(raw: unknown, format: (value: unknown) => string): { height: number; label: string } {
  const height = Number(raw);
  return { height: Number.isFinite(height) ? height : 0, label: format(raw) };
}
