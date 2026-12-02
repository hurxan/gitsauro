// App-wide dialog and context-menu state. Components call ask()/openMenu(); App renders them.

export interface DialogRequest {
  title: string;
  message?: string;
  /** Shows a text field. */
  input?: { label: string; value?: string; placeholder?: string; secret?: boolean };
  /** Second text field (e.g. remote URL). */
  input2?: { label: string; value?: string; placeholder?: string; optional?: boolean };
  /** Shows radio choices; the first is preselected. */
  choices?: { value: string; label: string; hint?: string }[];
  /** Shows a checkbox. */
  check?: { label: string; value: boolean };
  confirm: string;
  danger?: boolean;
}

export interface DialogResult {
  value: string;
  value2: string;
  choice: string;
  checked: boolean;
}

export const dialog = $state<{ req: DialogRequest | null; resolve: ((r: DialogResult | null) => void) | null }>({
  req: null,
  resolve: null,
});

/** Opens a dialog; resolves with the answers, or null if cancelled. */
export function ask(req: DialogRequest): Promise<DialogResult | null> {
  dialog.resolve?.(null);
  return new Promise((resolve) => {
    dialog.req = req;
    dialog.resolve = resolve;
  });
}

export function closeDialog(result: DialogResult | null) {
  const r = dialog.resolve;
  dialog.req = null;
  dialog.resolve = null;
  r?.(result);
}

export type MenuItem = { label: string; action: () => void; danger?: boolean; disabled?: boolean } | "separator";

export const menu = $state<{ x: number; y: number; items: MenuItem[] }>({ x: 0, y: 0, items: [] });

export function openMenu(e: MouseEvent, items: MenuItem[]) {
  e.preventDefault();
  e.stopPropagation();
  menu.x = e.clientX;
  menu.y = e.clientY;
  menu.items = items;
}

export const closeMenu = () => (menu.items = []);

/** The running network operation, fed by `git-progress` events. */
export const progress = $state<{ op: string | null; line: string; percent: number | null }>({
  op: null,
  line: "",
  percent: null,
});
