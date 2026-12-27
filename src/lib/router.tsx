import { createHashRouter, Navigate } from "react-router-dom";
import { App } from "../App";
import { RouteErrorBoundary } from "../components/RouteErrorBoundary";
import { PlayTab } from "../components/tabs/PlayTab";
import { perAccount } from "../components/account/perAccount";
// DISABLED: Advent Calendar (seasonal feature)
// import { AdventCalendarTab } from "../components/advent-calendar/AdventCalendarTab";

const pages = {
  profiles: async () => ({
    Component: (await import("../components/tabs/ProfilesTabV2")).ProfilesTabV2,
  }),
  profileDetail: async () => ({
    Component: (await import("../components/profiles/ProfileDetailViewV2Wrapper")).ProfileDetailViewV2Wrapper,
  }),
  syncPacks: async () => ({
    Component: (await import("../components/sync-packs/SyncPacksPage")).SyncPacksPage,
  }),
  mods: async () => ({
    Component: (await import("../components/tabs/ModrinthTabV2")).ModrinthTabV2,
  }),
  modDetail: async () => ({
    Component: (await import("../components/mods/ModDetailPage")).ModDetailPage,
  }),
  skins: async () => ({
    Component: perAccount((await import("../components/tabs/SkinsTab")).SkinsTab),
  }),
  capes: async () => ({
    Component: perAccount((await import("../components/tabs/StoreTab")).StoreTab),
  }),
  clips: async () => ({
    Component: (await import("../components/tabs/ClipsPage")).ClipsPage,
  }),
};

export async function preloadPages() {
  for (const load of Object.values(pages)) {
    await load().catch((error) => console.warn("[Router] Could not preload a page:", error));
  }
}

export const router = createHashRouter([
  {
    path: "/",
    element: <App />,
    errorElement: <RouteErrorBoundary />,
    children: [
      {
        index: true,
        element: <Navigate to="/play" replace />,
      },
      {
        path: "play",
        element: <PlayTab />,
      },
      {
        path: "profiles",
        lazy: pages.profiles,
      },
      {
        path: "profilesv2/:profileId",
        lazy: pages.profileDetail,
      },
      {
        path: "profiles/:profileId",
        lazy: pages.profileDetail,
      },
      {
        path: "sync-packs",
        lazy: pages.syncPacks,
      },
      {
        path: "mods",
        lazy: pages.mods,
      },
      {
        path: "mods/:source/:projectId",
        lazy: pages.modDetail,
      },
      {
        path: "skins",
        lazy: pages.skins,
      },
      {
        path: "capes",
        lazy: pages.capes,
      },
      {
        path: "clips",
        lazy: pages.clips,
      },
      // DISABLED: Advent Calendar (seasonal feature)
      // {
      //   path: "advent-calendar",
      //   element: <AdventCalendarTab />,
      // },
    ],
  },
]);

