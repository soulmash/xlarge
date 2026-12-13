// The published list, as the pricing page and the try form both read it
// (spec 146, spec 173). Amounts are minor units. The split into a decimal
// is integer, the same one the subscription screen uses, so a float never
// rounds a price.

import { money } from "./workspace";

export type PriceLine = {
  app: string | null;
  bundle: string | null;
  amount: number;
  quarter: number;
  year: number;
  outsideCap: boolean;
};

export type PriceList = {
  version: number;
  cap: number;
  quarter: number;
  year: number;
  lines: PriceLine[];
};

/** The month of the apps the try form has ticked, after the cap. */
export type PickedLine = {
  app: string;
  amount: number;
  outsideCap: boolean;
};

export type Picked = {
  month: number;
  lines: PickedLine[];
};

export type Prices = {
  currency: string;
  list: PriceList | null;
  picked?: Picked;
};

/** Turkish reads the lira, German the euro, English the dollar. That is
 *  the billing country's rule (spec 146) applied to the language being
 *  read, which is the country this page can see. */
export function countryOf(chosen: string): string {
  if (chosen === "tr") return "TR";
  if (chosen === "de") return "DE";
  return "US";
}

function minorUnits(amount: number): string {
  const negative = amount < 0;
  const minor = Math.abs(Math.trunc(amount));
  const whole = Math.trunc(minor / 100);
  const frac = minor % 100;
  return `${negative ? "-" : ""}${whole}.${String(frac).padStart(2, "0")}`;
}

export function figure(amount: number, currency: string): string {
  return money(minorUnits(amount), currency);
}

/** The published month of one ticked app, when the list has named it. */
export function pickedLine(prices: Prices | null, key: string): PickedLine | undefined {
  return prices?.picked?.lines.find((line) => line.app === key);
}
