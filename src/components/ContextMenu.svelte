<script lang="ts">
  import { closeMenu, menu } from "../lib/ui.svelte";

  let el: HTMLDivElement;
  // Keep the menu inside the window.
  let pos = $state({ x: 0, y: 0 });
  $effect(() => {
    const r = el.getBoundingClientRect();
    pos = { x: Math.min(menu.x, innerWidth - r.width - 4), y: Math.min(menu.y, innerHeight - r.height - 4) };
    (el.querySelector("button:not(:disabled)") as HTMLElement | null)?.focus();
  });

  function onkeydown(e: KeyboardEvent) {
    const buttons = [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape") closeMenu();
    else if (e.key === "ArrowDown") buttons[(i + 1) % buttons.length]?.focus();
    else if (e.key === "ArrowUp") buttons[(i - 1 + buttons.length) % buttons.length]?.focus();
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onmousedown={(e) => !el?.contains(e.target as Node) && closeMenu()} onblur={closeMenu} />

<div bind:this={el} class="menu" role="menu" tabindex="-1" style:left="{pos.x}px" style:top="{pos.y}px" {onkeydown}>
  {#each menu.items as item}
    {#if item === "separator"}
      <hr />
    {:else}
      <button role="menuitem" class:danger={item.danger} disabled={item.disabled} onclick={() => { closeMenu(); item.action(); }}>
        {item.label}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed; z-index: 40; min-width: 200px; padding: 4px; background: var(--bg);
    border: 1px solid var(--border); border-radius: 8px; box-shadow: 0 8px 24px rgba(0, 0, 0, 0.25);
    display: flex; flex-direction: column; outline: none;
  }
  button { background: none; border: none; text-align: left; padding: 5px 10px; border-radius: 5px; white-space: nowrap; }
  button:hover:not(:disabled), button:focus-visible { background: var(--selected); outline: none; }
  .danger { color: var(--del-fg); }
  hr { border: none; border-top: 1px solid var(--border); margin: 4px 2px; }
</style>
