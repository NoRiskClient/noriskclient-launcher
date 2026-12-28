import "./lib/block-native-context-menu";
import "./polyfills";
import React from "react";
import ReactDOM from "react-dom/client";
import { I18nextProvider } from "react-i18next";
import { FriendsWindow } from "./components/friends/window/FriendsWindow";
import { GlobalToaster } from "./components/ui/GlobalToaster";
import { GlobalModalPortal } from "./components/ui/GlobalModalPortal";
import i18n, { i18nReady } from "./i18n/i18n";
import { logError } from "./utils/logging-utils";
import { initializePaintMode } from "./utils/platform";
import { revealAfterFirstPaint } from "./utils/reveal-window";
import { ignoreFileDrops } from "./lib/file-drops";
import "./styles/globals.css";

ignoreFileDrops(window);

Promise.all([
  i18nReady,
  initializePaintMode().catch((error) => logError(`Could not check how the window is drawn: ${error}`)),
]).then(() => {
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <I18nextProvider i18n={i18n}>
        <FriendsWindow />
        <GlobalToaster />
        <GlobalModalPortal />
      </I18nextProvider>
    </React.StrictMode>,
  );

  revealAfterFirstPaint();
});
