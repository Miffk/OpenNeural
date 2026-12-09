<script lang="ts">
  import { app } from "../stores.svelte";
  import { t } from "../i18n/index.svelte";
  import { TriangleAlert } from "@lucide/svelte";
  import type { EngineKind } from "../types";

  let { kind }: { kind: EngineKind } = $props();
  const names: Record<EngineKind, string> = { llama: "llama.cpp", whisper: "whisper.cpp", diffusion: "stable-diffusion.cpp" };
  const status = $derived(app.engine(kind));
</script>

{#if status && !status.executable}
  <div class="alert warn">
    <TriangleAlert size={16} />
    <span class="grow">{t("common.engineMissing", { engine: names[kind] })}</span>
    <button class="btn sm primary" onclick={() => app.go("engines")}>{t("common.goEngines")}</button>
  </div>
{/if}
