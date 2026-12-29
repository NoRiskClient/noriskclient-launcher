import { invoke } from "@tauri-apps/api/core";

export async function revealItemInDir(path: string): Promise<void> {
  await invoke("reveal_file", { path });
}
