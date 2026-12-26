<script lang="ts">
  import { Check, ChevronDown } from '@lucide/svelte';
  import { tick } from 'svelte';
  import { portal } from './portal';

  export interface SelectOption {
    value: string | number;
    label: string;
    title?: string;
  }

  let {
    value,
    options,
    onchange,
    placeholder = 'Select…',
    disabled = false,
    mono = false,
    size = 'md',
    title = undefined,
    className = ''
  }: {
    value: string | number;
    options: SelectOption[];
    onchange: (value: string) => void;
    placeholder?: string;
    disabled?: boolean;
    mono?: boolean;
    size?: 'sm' | 'md';
    title?: string;
    className?: string;
  } = $props();

  let open = $state<boolean>(false);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let coords = $state<{ top: number; left: number; width: number; maxHeight: number }>({
    top: 0,
    left: 0,
    width: 140,
    maxHeight: 260
  });

  let currentLabel = $derived(
    options.find((o) => String(o.value) === String(value))?.label ?? placeholder
  );

  function positionMenu() {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const spaceBelow = window.innerHeight - rect.bottom - 12;
    const spaceAbove = rect.top - 12;
    const idealWidth = Math.max(rect.width, 110);
    const left = Math.min(rect.left, window.innerWidth - idealWidth - 10);

    if (spaceBelow >= 160 || spaceBelow >= spaceAbove) {
      coords = {
        top: rect.bottom + 5,
        left: Math.max(10, left),
        width: idealWidth,
        maxHeight: Math.min(280, Math.max(100, spaceBelow))
      };
    } else {
      const mh = Math.min(280, Math.max(100, spaceAbove));
      coords = {
        top: Math.max(10, rect.top - Math.min(mh, options.length * 30 + 10) - 5),
        left: Math.max(10, left),
        width: idealWidth,
        maxHeight: mh
      };
    }
  }

  async function toggle() {
    if (disabled) return;
    if (open) {
      open = false;
      return;
    }
    positionMenu();
    open = true;
    await tick();
    // Scroll selected item into view cleanly
    const active = menuEl?.querySelector('[data-selected="true"]');
    if (active instanceof HTMLElement) {
      active.scrollIntoView({ block: 'nearest' });
    }
  }

  function pick(val: string | number) {
    open = false;
    onchange(String(val));
  }

  function handleWindowClick(e: MouseEvent) {
    if (!open) return;
    const target = e.target as Node;
    if (triggerEl?.contains(target) || menuEl?.contains(target)) return;
    open = false;
  }

  function handleWindowKey(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      open = false;
    }
  }

  function handleScroll(e: Event) {
    if (!open) return;
    if (menuEl && e.target instanceof Node && menuEl.contains(e.target)) return;
    open = false;
  }
</script>

<svelte:window
  onclick={handleWindowClick}
  onkeydown={handleWindowKey}
  onresize={() => open && (open = false)}
  onscrollcapture={handleScroll}
/>

<button
  bind:this={triggerEl}
  type="button"
  {disabled}
  {title}
  onclick={toggle}
  class="inline-flex items-center justify-between rounded-md border border-white/[0.1] bg-[#1b1e25]/90 text-left text-zinc-200 transition-colors duration-150 hover:border-white/[0.18] hover:bg-[#22262e] focus:border-sky-400/50 focus:outline-none disabled:cursor-not-allowed disabled:opacity-45 {size === 'sm'
    ? 'gap-1.5 px-2 py-0.5 text-[11px]'
    : 'gap-2 px-2.5 py-1 text-[11.5px]'} {mono ? 'mono' : ''} {className}"
>
  <span class="truncate">{currentLabel}</span>
  <ChevronDown
    class="h-3 w-3 shrink-0 text-zinc-400 transition-transform duration-150 {open ? 'rotate-180 text-zinc-200' : ''}"
  />
</button>

{#if open}
  <div
    {@attach portal}
    bind:this={menuEl}
    role="listbox"
    style="top: {coords.top}px; left: {coords.left}px; min-width: {coords.width}px; max-height: {coords.maxHeight}px;"
    class="animate-popover fixed z-[70] overflow-y-auto rounded-lg border border-white/[0.13] bg-[#1c1f26]/95 p-1 shadow-2xl backdrop-blur-xl"
  >
    {#each options as opt}
      <button
        type="button"
        role="option"
        aria-selected={String(opt.value) === String(value)}
        data-selected={String(opt.value) === String(value)}
        title={opt.title}
        onclick={() => pick(opt.value)}
        class="flex w-full items-center justify-between gap-3 rounded-md px-2.5 py-1.5 text-left text-[11.5px] whitespace-nowrap transition-colors duration-100 {mono ? 'mono' : ''} {String(opt.value) === String(value)
          ? 'bg-white/[0.1] text-white'
          : 'text-zinc-300 hover:bg-white/[0.07] hover:text-white'}"
      >
        <span>{opt.label}</span>
        {#if String(opt.value) === String(value)}
          <Check class="h-3 w-3 shrink-0 text-sky-400" />
        {/if}
      </button>
    {/each}
  </div>
{/if}
