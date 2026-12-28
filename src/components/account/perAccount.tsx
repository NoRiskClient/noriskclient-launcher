import type { ComponentType } from "react";
import { useAccountScope } from "../../hooks/useAccountScope";

export const perAccount = (Page: ComponentType) =>
  function PerAccount() {
    return <Page key={useAccountScope()} />;
  };
