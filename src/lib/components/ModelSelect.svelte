<script lang="ts">
  import { app } from "../stores.svelte";
  import { t } from "../i18n/index.svelte";
  import type { ModelKind } from "../types";

  let { kinds, value = $bindable(), disabled = false }: { kinds: ModelKind[]; value: string | null; disabled?: boolean } = $props();

  const options = $derived(app.models.filter((m) => kinds.includes(m.kind) && !m.missing));

  $effect(() => {
    if (value && !options.some((o) => o.id === value)) value = null;
    if (!value && options.length) value = options[0].id;
  });
</script>

<select class="input" bind:value {disabled}>
  {#if !options.length}<option value={null}>{t("common.noModels")}</option>{/if}
  {#each options as m (m.id)}
    <option value={m.id}>{m.name}{m.quant ? ` · ${m.quant}` : ""}</option>
  {/each}
</select>
