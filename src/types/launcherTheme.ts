export interface LauncherTheme {
  id: string;
  name: string;
  accent: string;
  background: {
    kind: string;
    url: string;
  };
  effect?: string | null;
}
