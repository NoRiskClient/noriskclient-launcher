/** A launcher theme the account owns, from the backend's catalog. */
export interface LauncherTheme {
  id: string;
  name: string;
  /** Base accent colour, `#RRGGBB`. */
  accent: string;
  background: {
    /** `image` or `video`; anything else shows no background. */
    kind: string;
    url: string;
  };
  /** Effect by name, e.g. `snow`; an unknown one shows nothing. */
  effect?: string | null;
}
