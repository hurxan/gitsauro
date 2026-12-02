<script lang="ts" module>
  import type { BlobSource } from "../../lib/types";

  const MIME: Record<string, string> = {
    png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp",
    bmp: "image/bmp", ico: "image/x-icon", avif: "image/avif",
  };
  // SVG is excluded on purpose: it can carry scripts, and git output is untrusted.
  export const imageMime = (path: string) => MIME[path.split(".").pop()?.toLowerCase() ?? ""];

  export interface ImageSides {
    old: { path: string; source: BlobSource } | null;
    new: { path: string; source: BlobSource } | null;
  }
</script>

<script lang="ts">
  import { api } from "../../lib/api";
  import { t } from "../../lib/i18n";

  let { sides }: { sides: ImageSides } = $props();

  type Loaded = { url: string | null; w: number; h: number; bytes: number };
  let left = $state<Loaded | null>(null);
  let right = $state<Loaded | null>(null);

  async function load(side: ImageSides["old"]): Promise<Loaded> {
    if (!side) return { url: null, w: 0, h: 0, bytes: 0 };
    const b64 = await api.readBlob(side.path, side.source).catch(() => null);
    const mime = imageMime(side.path);
    if (!b64 || !mime) return { url: null, w: 0, h: 0, bytes: 0 };
    const url = `data:${mime};base64,${b64}`;
    const dims = await new Promise<[number, number]>((res) => {
      const img = new Image();
      img.onload = () => res([img.naturalWidth, img.naturalHeight]);
      img.onerror = () => res([0, 0]);
      img.src = url;
    });
    return { url, w: dims[0], h: dims[1], bytes: Math.floor((b64.length * 3) / 4) };
  }

  $effect(() => {
    const s = sides;
    left = right = null;
    let stale = false;
    load(s.old).then((l) => !stale && (left = l));
    load(s.new).then((r) => !stale && (right = r));
    return () => (stale = true);
  });

  const kb = (n: number) => (n > 1024 * 1024 ? `${(n / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);
</script>

<div class="imgdiff">
  {#each [[t.before, left, "del"], [t.after, right, "add"]] as [label, img, cls]}
    {@const i = img as Loaded | null}
    <figure class={cls as string}>
      <figcaption>{label}{#if i?.url} · {i.w}×{i.h} · {kb(i.bytes)}{/if}</figcaption>
      <div class="frame">
        {#if !i}<span class="muted">{t.loading}</span>
        {:else if i.url}<img src={i.url} alt={label as string} />
        {:else}<span class="muted">{t.noImage}</span>{/if}
      </div>
    </figure>
  {/each}
</div>

<style>
  .imgdiff { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; padding: 12px; overflow: auto; }
  figure { margin: 0; display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  figcaption { font-size: 12px; color: var(--fg-2); }
  .del figcaption { color: var(--del-fg); }
  .add figcaption { color: var(--add-fg); }
  .frame {
    border: 1px solid var(--border); border-radius: var(--radius); min-height: 120px; display: grid; place-items: center; padding: 8px;
    background: repeating-conic-gradient(var(--bg-3) 0 25%, var(--bg) 0 50%) 0 0 / 16px 16px;
  }
  img { max-width: 100%; max-height: 60vh; image-rendering: auto; }
  .muted { color: var(--fg-2); font-size: 12px; }
</style>
