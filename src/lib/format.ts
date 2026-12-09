import { i18n } from "./i18n/index.svelte";

const GB = 1024 ** 3;

const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];

/** Human-readable size with localized units (GB, ГБ, Go…). */
export function bytes(n: number | null | undefined, digits = 1): string {
  if (n == null || !isFinite(n)) return "—";
  let v = n;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  const maximumFractionDigits = i >= 3 ? digits : 0;
  try {
    return new Intl.NumberFormat(i18n.locale, { style: "unit", unit: UNITS[i], unitDisplay: "short", maximumFractionDigits }).format(v);
  } catch {
    return `${v.toFixed(maximumFractionDigits)} ${["B", "KB", "MB", "GB", "TB"][i]}`;
  }
}

export function gb(n: number | null | undefined, digits = 1): string {
  if (n == null) return "—";
  return (n / GB).toLocaleString(i18n.locale, { maximumFractionDigits: digits });
}

export function speed(bps: number): string {
  return `${bytes(bps)}/s`;
}

export function num(n: number | null | undefined, digits = 0): string {
  if (n == null || !isFinite(n)) return "—";
  return n.toLocaleString(i18n.locale, { maximumFractionDigits: digits });
}

export function compact(n: number): string {
  return new Intl.NumberFormat(i18n.locale, { notation: "compact", maximumFractionDigits: 1 }).format(n);
}

export function duration(secs: number | null | undefined): string {
  if (secs == null || !isFinite(secs)) return "—";
  const s = Math.round(secs);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}:${String(s % 60).padStart(2, "0")}`;
  return `${Math.floor(m / 60)}:${String(m % 60).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

export function ms(n: number | null | undefined): string {
  if (n == null) return "—";
  return n < 1000 ? `${Math.round(n)} ms` : `${(n / 1000).toFixed(1)} s`;
}

export function date(iso: string | null | undefined): string {
  if (!iso) return "—";
  return new Date(iso).toLocaleString(i18n.locale, { dateStyle: "medium", timeStyle: "short" });
}

export function timestamp(msTotal: number): string {
  const s = Math.floor(msTotal / 1000);
  const m = Math.floor(s / 60);
  const h = Math.floor(m / 60);
  const pad = (x: number) => String(x).padStart(2, "0");
  return h > 0 ? `${h}:${pad(m % 60)}:${pad(s % 60)}` : `${pad(m)}:${pad(s % 60)}`;
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}
