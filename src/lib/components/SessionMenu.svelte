<script lang="ts">
  // "…" menu of a session: rename and delete.
  import { sessions } from "../sessions.svelte";
  import { t } from "../i18n/index.svelte";
  import Icon from "./Icon.svelte";
  import Popover from "./Popover.svelte";
  import Modal from "./Modal.svelte";
  import type { Chat } from "../types";

  let { session, small = false, align = "end" }: { session: Chat; small?: boolean; align?: "start" | "end" } = $props();

  let open = $state(false);
  let renaming = $state(false);
  let deleting = $state(false);
  let title = $state("");
  let deleteFiles = $state(true);
  const hasFiles = $derived(session.kind !== "chat");

  function startRename(close: () => void) {
    close();
    title = session.title;
    renaming = true;
  }

  async function rename() {
    await sessions.rename(session, title);
    renaming = false;
  }

  async function remove() {
    await sessions.remove(session.id, hasFiles && deleteFiles);
    deleting = false;
  }
</script>

<Popover bind:open placement="down" {align} width={200}>
  {#snippet trigger(toggle, isOpen)}
    <button class="more" class:small class:open={isOpen} onclick={(e) => { e.stopPropagation(); toggle(); }} title={t("session.menu")}>
      <Icon name="more" size={small ? 16 : 18} />
    </button>
  {/snippet}
  {#snippet children(close)}
    <button class="menu-item" onclick={() => startRename(close)}><Icon name="edit" size={15} />{t("session.rename")}</button>
    <button class="menu-item danger" disabled={!!sessions.runs[session.id]} onclick={() => { close(); deleting = true; }}><Icon name="trash" size={15} />{t("common.delete")}</button>
  {/snippet}
</Popover>

{#if renaming}
  <Modal title={t("session.rename")} onclose={() => (renaming = false)} width={460}>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input" bind:value={title} autofocus onkeydown={(e) => e.key === "Enter" && rename()} />
    {#snippet footer()}
      <button class="btn" onclick={() => (renaming = false)}>{t("common.cancel")}</button>
      <button class="btn primary" onclick={rename} disabled={!title.trim()}>{t("common.save")}</button>
    {/snippet}
  </Modal>
{/if}

{#if deleting}
  <Modal title={t("session.deleteTitle")} onclose={() => (deleting = false)} width={460}>
    <p>{t("session.deleteConfirm", { name: session.title })}</p>
    {#if hasFiles}<label class="check"><input type="checkbox" bind:checked={deleteFiles} />{t("session.deleteFiles")}</label>{/if}
    {#snippet footer()}
      <button class="btn" onclick={() => (deleting = false)}>{t("common.cancel")}</button>
      <button class="btn danger" onclick={remove}><Icon name="trash" size={15} />{t("common.delete")}</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .more {
    display: inline-flex; align-items: center; justify-content: center; width: 32px; height: 32px; border-radius: 8px; border: 0;
    background: transparent; color: var(--text-2); cursor: pointer;
  }
  .more.small { width: 26px; height: 26px; }
  .more:hover, .more.open { background: var(--bg-hover); color: var(--text); }
</style>
