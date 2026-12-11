<script lang="ts">
  import { t } from "../i18n/index.svelte";
  import { gb, num } from "../format";
  import type { FitReport } from "../types";

  let { fit, detailed = false }: { fit: FitReport; detailed?: boolean } = $props();

  const tone = $derived({ fullGpu: "green", partial: "yellow", cpuOnly: "orange", tooLarge: "red" }[fit.fit]);
  const hint = $derived(
    fit.fit === "partial"
      ? t("fit.partial.hint", { layers: fit.gpuLayers ?? "?", total: fit.totalLayers ?? "?" })
      : t(`fit.${fit.fit}.hint` as any),
  );
  const title = $derived(
    [hint, t("fit.needs", { n: gb(fit.requiredBytes) }), ...fit.notes.map((n) => t(`fit.note.${n}` as any))].join("\n"),
  );
</script>

{#if detailed}
  <div class="detail">
    <div class="row">
      <span class="chip {tone}"><span class="dot"></span>{t(`fit.${fit.fit}` as any)}</span>
      {#if fit.estTokensPerSec && fit.fit !== "tooLarge"}<span class="chip">{t("fit.speed", { n: num(fit.estTokensPerSec) })}</span>{/if}
      <span class="faint small">{t("fit.needs", { n: gb(fit.requiredBytes) })}</span>
    </div>
    <p class="small muted">{hint}</p>
    {#each fit.notes as note}<p class="small faint">• {t(`fit.note.${note}` as any)}</p>{/each}
  </div>
{:else}
  <span class="chip compact {tone}" {title}>
    <span class="dot"></span>{t(`fit.${fit.fit}` as any)}
    {#if fit.estTokensPerSec && fit.fit !== "tooLarge"}<span class="sep">·</span>{t("fit.speed", { n: num(fit.estTokensPerSec) })}{/if}
  </span>
{/if}

<style>
  .dot { width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
  .sep { opacity: .6; }
  /* Keep its own width inside column layouts (model menus, cards). */
  .compact { align-self: flex-start; width: fit-content; }
  .detail { display: flex; flex-direction: column; gap: 6px; }
</style>
