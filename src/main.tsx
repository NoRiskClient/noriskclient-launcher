import "./lib/block-native-context-menu";
import "./polyfills";
import { disableBackdropBlurOnLinux, initializeClipSupport, initializePaintMode } from "./utils/platform";
import ReactDOM from "react-dom/client";
import { RouterProvider } from "react-router-dom";
import { I18nextProvider } from "react-i18next";
import { isMobile } from "./lib/platform";
import { preloadPages, router } from "./lib/router";
import { initializeMediaSrc } from "./utils/media-src";
import { logError } from "./utils/logging-utils";
import i18n, { i18nReady } from "./i18n/i18n";
import "./styles/globals.css";

const PRELOAD_PAGES_AFTER_MS = 2000;

disableBackdropBlurOnLinux();

const render = () => ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <I18nextProvider i18n={i18n}>
    <RouterProvider router={router} useTransitions={false} />
  </I18nextProvider>,
);

Promise.all([
  i18nReady,
  initializeClipSupport().catch((error) => logError(`Could not check clip support: ${error}`)),
  initializePaintMode().catch((error) => logError(`Could not check how the window is drawn: ${error}`)),
  initializeMediaSrc().catch((error) => logError(`Could not prepare clip playback: ${error}`)),
]).finally(() => {
  render();
  if (!isMobile) setTimeout(preloadPages, PRELOAD_PAGES_AFTER_MS);
});
