<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../lib/api";
  import { app } from "../lib/stores.svelte";
  import { sessions } from "../lib/sessions.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { bytes, num } from "../lib/format";
  import Modal from "../lib/components/Modal.svelte";
  import ModelEditModal from "../lib/components/ModelEditModal.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import type { LibraryModel, ModelKind } from "../lib/types";

  let filter = $state<ModelKind | "all">("all");
  let query = $state("");
  let scanning = $state(false);
  let editing = $state<LibraryModel | null>(null);
  let deleting = $state<LibraryModel | null>(null);
  let deleteFiles = $state(false);

  const kinds: (ModelKind | "all")[] = ["all", "llm", "image", "video", "speech", "component"];
  const list = $derived(
    app.models
      .filter((m) => filter === "all" || m.kind === filter)
      .filter((m) => !query || `${m.name} ${m.repo ?? ""} ${m.path}`.toLowerCase().includes(query.toLowerCase())),
  );
  const counts = $derived(Object.fromEntries(kinds.map((k) => [k, k === "all" ? app.models.length : app.models.filter((m) => m.kind === k).length])));

  async function importFiles() {
    const paths = await open({
      multiple: true,
      filters: [{ name: "Models", extensions: ["gguf", "safetensors", "ckpt", "sft", "bin"] }],
    });
    if (!paths) return;
    const list = Array.isArray(paths) ? paths : [paths];
    await app.attempt(() => api.importModels(list));
  }

  async function scan() {
    scanning = true;
    const r = await app.attempt(() => api.scanModels());
    scanning = false;
    if (r) app.toast("success", t("library.scanDone", { added: r.added, skipped: r.skipped }));
  }

  function askDelete(m: LibraryModel) {
    deleting = m;
    deleteFiles = m.managed;
  }

  async function confirmDelete() {
    if (!deleting) return;
    const id = deleting.id;
    deleting = null;
    await app.attempt(() => api.deleteModel(id, deleteFiles));
  }

  function use(m: LibraryModel) {
    const kind = ({ llm: "chat", image: "image", video: "video", speech: "speech", component: null } as const)[m.kind];
    if (!kind) return;
    sessions.setModel(kind, m.id);
    sessions.create(kind);
  }

  const kindTone: Record<ModelKind, string> = { llm: "accent", image: "green", video: "orange", speech: "yellow", component: "" };
</script>

<div class="col" style="gap: 16px">
  <div class="row wrap">
    <div class="tabs">
      {#each kinds as k}
        <button class:active={filter === k} onclick={() => (filter = k)}>
          {k === "all" ? t("common.all") : t(`library.kind.${k}` as MessageKey)}<span class="faint small">{counts[k]}</span>
        </button>
      {/each}
    </div>
    <div class="search grow"><Icon name="search" size={15} /><input class="input" placeholder={t("library.filter")} bind:value={query} /></div>
    <button class="btn" onclick={scan} disabled={scanning}><Icon name={scanning ? "loader" : "folder"} size={16} />{t("library.scan")}</button>
    <button class="btn primary" onclick={importFiles}><Icon name="plus" size={16} />{t("library.import")}</button>
  </div>

  {#if !app.models.length}
    <div class="empty card">
      <p>{t("library.empty")}</p>
      <div class="row">
        <button class="btn primary" onclick={() => app.openModels("catalog")}><Icon name="models" size={16} />{t("common.goDiscover")}</button>
        <button class="btn" onclick={importFiles}><Icon name="plus" size={16} />{t("library.import")}</button>
      </div>
    </div>
  {:else}
    <div class="card list">
      {#each list as m (m.id)}
        <div class="model" class:missing={m.missing}>
          <div class="grow col" style="gap: 3px; min-width: 0">
            <div class="row">
              <span class="name ellipsis">{m.name}</span>
              <span class="chip {kindTone[m.kind]}">{t(`library.kind.${m.kind}` as MessageKey)}</span>
              {#if m.missing}<span class="chip red"><Icon name="warning" size={11} />{t("library.missing")}</span>{/if}
              {#if app.llm?.modelId === m.id}<span class="chip green">{t("picker.loaded")}</span>{/if}
            </div>
            <div class="row wrap small faint">
              <span>{bytes(m.size)}</span>
              {#if m.quant}<span class="mono">· {m.quant}</span>{/if}
              {#if m.params}<span>· {t("discover.params", { n: num(m.params / 1e9, 1) })}</span>{/if}
              {#if m.gguf?.architecture}<span class="mono">· {m.gguf.architecture}</span>{/if}
              {#if m.role}<span>· {t(`library.role.${m.role}` as MessageKey)}</span>{/if}
              {#if m.mmproj}<span class="row" style="gap: 3px">· <Icon name="eye" size={13} />{t("library.vision")}</span>{/if}
              <span>· {m.source}</span>
            </div>
            <div class="small faint mono ellipsis" title={m.path}>{m.repo ?? m.path}</div>
          </div>
          <div class="row actions">
            {#if m.kind === "llm"}<button class="btn sm" disabled={m.missing} onclick={() => use(m)}><Icon name="chat" size={14} />{t("library.useInChat")}</button>
            {:else if m.kind === "image" || m.kind === "video"}<button class="btn sm" disabled={m.missing} onclick={() => use(m)}><Icon name="sparkle" size={14} />{t("library.useInImages")}</button>
            {:else if m.kind === "speech"}<button class="btn sm" disabled={m.missing} onclick={() => use(m)}><Icon name="speech" size={14} />{t("library.useInSpeech")}</button>{/if}
            <button class="btn sm icon ghost" title={t("common.edit")} onclick={() => (editing = m)}><Icon name="edit" size={15} /></button>
            <button class="btn sm icon ghost" title={t("common.openFolder")} disabled={m.missing} onclick={() => revealItemInDir(m.path)}><Icon name="folder" size={15} /></button>
            <button class="btn sm icon ghost danger" title={t("common.delete")} onclick={() => askDelete(m)}><Icon name="trash" size={15} /></button>
          </div>
        </div>
      {:else}
        <div class="empty">{t("discover.noResults")}</div>
      {/each}
    </div>
  {/if}
</div>

{#if editing}<ModelEditModal model={editing} onclose={() => (editing = null)} />{/if}

{#if deleting}
  <Modal title={t("common.delete")} onclose={() => (deleting = null)} width={460}>
    <p>{t("library.deleteConfirm", { name: deleting.name })}</p>
    {#if !deleting.missing}
      <label class="check"><input type="checkbox" bind:checked={deleteFiles} />{t("library.deleteFiles")}</label>
    {/if}
    {#snippet footer()}
      <button class="btn" onclick={() => (deleting = null)}>{t("common.cancel")}</button>
      <button class="btn primary" style="background: var(--red); border-color: var(--red)" onclick={confirmDelete}>{t("common.delete")}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .search { position: relative; min-width: 200px; }
  .search :global(svg) { position: absolute; left: 10px; top: 10px; color: var(--text-3); }
  .search .input { padding-left: 32px; }
  .tabs button span { margin-left: 2px; }
  .list { padding: 4px; }
  .model { display: flex; align-items: center; gap: 16px; padding: 12px; border-radius: 8px; }
  .model:hover { background: var(--bg-hover); }
  .model + .model { border-top: 1px solid var(--border); }
  .model.missing .name { color: var(--text-3); }
  .name { font-weight: 600; }
  .actions { flex-shrink: 0; }
</style>
