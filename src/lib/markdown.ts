import { marked } from "marked";
import DOMPurify from "dompurify";
import { openUrl } from "@tauri-apps/plugin-opener";
import { t } from "./i18n/index.svelte";

marked.setOptions({ gfm: true, breaks: true });

export function renderMarkdown(text: string): string {
  const html = marked.parse(text, { async: false }) as string;
  const safe = DOMPurify.sanitize(html, { USE_PROFILES: { html: true } });
  // Each code block gets a copy button (added after sanitizing, so it is our own markup).
  const label = escapeAttr(t("common.copy"));
  return safe.replace(/<pre>/g, `<div class="code-block"><button type="button" class="code-copy" title="${label}" aria-label="${label}"></button><pre>`).replace(/<\/pre>/g, "</pre></div>");
}

function escapeAttr(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
}

/**
 * Click handler for containers with rendered markdown: links open in the system
 * browser instead of the app window, and code copy buttons copy their block.
 */
export function handleLinkClick(e: MouseEvent) {
  const target = e.target as HTMLElement;
  const copy = target.closest<HTMLButtonElement>(".code-copy");
  if (copy) {
    const code = copy.parentElement?.querySelector("pre")?.textContent ?? "";
    navigator.clipboard.writeText(code).then(() => {
      copy.classList.add("done");
      setTimeout(() => copy.classList.remove("done"), 1500);
    });
    return;
  }
  const a = target.closest("a");
  if (!a) return;
  e.preventDefault();
  const href = a.getAttribute("href");
  if (href && /^https?:\/\//.test(href)) openUrl(href);
}
