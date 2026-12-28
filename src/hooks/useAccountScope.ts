import { useSyncExternalStore } from "react";
import { accountScope } from "../lib/account-scope";

export const useAccountScope = () => useSyncExternalStore(accountScope.onChange, accountScope.current);
