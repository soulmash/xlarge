import { toServer } from "./door";

export type Language = {
  tag: string;
  endonym: string;
  direction: "ltr" | "rtl";
};

async function registry(): Promise<Language[]> {
  try {
    const response = await fetch(toServer("/api/v1/languages"));
    if (response.ok) {
      const { languages } = await response.json();
      if (Array.isArray(languages) && languages.length && languages.every((entry) =>
        typeof entry?.tag === "string" && entry.tag && typeof entry.endonym === "string" &&
        (entry.direction === "ltr" || entry.direction === "rtl")
      )) return languages;
    }
  } catch {
    // Offline or on an older server, keep the three shipped languages available.
  }
  return [
    // turkish-on-purpose: the picker shows each language's own name.
    { tag: "tr", endonym: "Türkçe", direction: "ltr" },
    { tag: "en", endonym: "English", direction: "ltr" },
    { tag: "de", endonym: "Deutsch", direction: "ltr" },
  ];
}

// Resolve the registry before i18n reads the browser's saved pair.
export const languages = await registry();

export function registered(tag: string | null): Language | undefined {
  return languages.find((entry) => entry.tag.toLowerCase() === tag?.toLowerCase());
}
