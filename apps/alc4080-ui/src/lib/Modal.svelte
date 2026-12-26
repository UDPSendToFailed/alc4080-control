<script lang="ts">
  import type { Snippet } from 'svelte';
  import { portal } from './portal';

  let {
    open = false,
    onClose,
    maxWidth = 'max-w-md',
    labelledBy,
    children
  }: {
    open: boolean;
    onClose: () => void;
    maxWidth?: string;
    labelledBy?: string;
    children: Snippet;
  } = $props();

  function onKeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
  }
</script>

<svelte:window onkeydown={onKeydown} />

{#if open}
  <div
    {@attach portal}
    role="presentation"
    onclick={onClose}
    class="animate-fade fixed inset-0 z-50 flex items-center justify-center rounded-xl bg-black/55 p-4 backdrop-blur-md"
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby={labelledBy}
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === 'Escape' && onClose()}
      class="animate-modal w-full {maxWidth} rounded-xl border border-white/[0.14] bg-[#181b21]/92 p-5 text-zinc-100 shadow-2xl backdrop-blur-xl"
    >
      {@render children()}
    </div>
  </div>
{/if}
