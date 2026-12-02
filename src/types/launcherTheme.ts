// A theme the account owns, from the backend catalog
export interface LauncherTheme {
  id: string;
  name: string;
  // #RRGGBB
  accent: string;
  background: {
    // image | video, anything else shows nothing
    kind: string;
    url: string;
  };
  // e.g. snow, an unknown one shows nothing
  effect?: string | null;
}
