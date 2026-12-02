// List/tree choice shared by every file list, remembered across sessions.
const KEY = "gitsauro.fileTree";
export const fileListPrefs = $state({ tree: localStorage.getItem(KEY) === "1" });
$effect.root(() => {
  $effect(() => localStorage.setItem(KEY, fileListPrefs.tree ? "1" : "0"));
});
