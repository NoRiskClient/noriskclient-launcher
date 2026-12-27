import { invoke } from "@tauri-apps/api/core";

interface AccountDeletion {
  dueAt: number | null;
}

const dueAt = (deletion: AccountDeletion) => deletion.dueAt;

export const getAccountDeletion = () => invoke<AccountDeletion>("get_account_deletion").then(dueAt);

export const requestAccountDeletion = () => invoke<AccountDeletion>("request_account_deletion").then(dueAt);

export const cancelAccountDeletion = () => invoke<AccountDeletion>("cancel_account_deletion").then(dueAt);
