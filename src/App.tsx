import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import React from "react";
import { AboutScreen } from "./components/AboutScreen";
import { ChooseIpodSheet } from "./components/device/ChooseIpodSheet";
import { CoverCheckScreen } from "./components/device/CoverCheckScreen";
import { DeviceScreen } from "./components/device/DeviceScreen";
import { HomeScreen } from "./components/HomeScreen";
import { LibraryScreen } from "./components/library/LibraryScreen";
import { Notices } from "./components/Notices";
import { MusicFoldersSheet } from "./components/sync/MusicFoldersSheet";
import { SyncScreen } from "./components/sync/SyncScreen";
import { SyncSheet } from "./components/sync/SyncSheet";
import { Sheet } from "./components/ui/Sheet";
import { SyncLog } from "./components/ui/SyncLog";
import { TaskSheet } from "./components/ui/TaskSheet";
import { useAppVersion } from "./hooks/useAppVersion";
import { cn } from "./lib/cn";
import { appendSessionLog, startSessionLog } from "./lib/sessionLog";
import { closeSyncRequest, startApp, useApp } from "./lib/store";
import "./App.css";

export type ScreenName = "home" | "sync" | "library" | "device" | "covers";

interface AppProps {
  initialScreen?: ScreenName;
  /** Tests start the store themselves. */
  autoStart?: boolean;
}

export default function App({ initialScreen = "home", autoStart = true }: AppProps) {
  const [screen, setScreen] = React.useState<ScreenName>(initialScreen);
  const [libraryIssues, setLibraryIssues] = React.useState(false);
  const [about, setAbout] = React.useState(false);
  const reducedMotion = useReducedMotion();
  const version = useAppVersion();
  const { folderChoice, choosingDevice, syncRequest, settings } = useApp();

  React.useEffect(() => {
    if (!autoStart) return;
    startSessionLog();
    void startApp();
  }, [autoStart]);

  React.useEffect(() => {
    if (autoStart && version) appendSessionLog(`PodSync ${version} started.`);
  }, [autoStart, version]);

  function open(next: ScreenName) {
    setLibraryIssues(false);
    setScreen(next);
  }

  const home = () => open("home");
  const full = screen === "sync" || screen === "library";

  function renderScreen() {
    switch (screen) {
      case "home":
        return <HomeScreen onOpen={open} />;
      case "sync":
        return <SyncScreen onBack={home} />;
      case "library":
        return <LibraryScreen onBack={home} initialTab={libraryIssues ? "issues" : "albums"} />;
      case "device":
        return (
          <DeviceScreen
            onBack={home}
            onOpenLibraryIssues={() => {
              setLibraryIssues(true);
              setScreen("library");
            }}
            onOpenCoverCheck={() => setScreen("covers")}
          />
        );
      case "covers":
        return <CoverCheckScreen onBack={() => setScreen("device")} />;
    }
  }

  return (
    <main className="app-surface relative flex h-full min-h-0 flex-col overflow-clip">
      <div
        className={cn(
          "min-h-0 flex-1 overscroll-none",
          full ? "overflow-clip" : "overflow-x-hidden overflow-y-auto",
        )}
      >
        <div className="flex h-full flex-col items-center">
          <AnimatePresence mode="wait">
            <motion.div
              key={screen}
              className={cn(
                "w-full shrink-0",
                full ? "h-full" : "my-auto",
                screen === "home" && "px-6 py-10",
                (screen === "device" || screen === "covers") && "mx-auto max-w-[52rem] px-8 py-6",
              )}
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              transition={{ duration: reducedMotion ? 0 : 0.16 }}
            >
              {renderScreen()}
            </motion.div>
          </AnimatePresence>
        </div>
      </div>
      <footer className="app-footer">
        <SyncLog />
        <span className="justify-self-center text-body">
          {version ? `PodSync ${version}` : "PodSync"}
        </span>
        <button
          type="button"
          className="footer-link justify-self-end"
          onClick={() => setAbout(true)}
        >
          <span className="info-mark" aria-hidden="true">
            i
          </span>
          About
        </button>
      </footer>
      <Notices />
      <TaskSheet />
      {folderChoice.open && <MusicFoldersSheet />}
      {choosingDevice && <ChooseIpodSheet />}
      {syncRequest && (
        <SyncSheet
          albumIds={syncRequest.albumIds}
          auto={syncRequest.auto ? { eject: settings.autoEject } : undefined}
          onClose={closeSyncRequest}
        />
      )}
      {about && (
        <Sheet label="About PodSync" onDismiss={() => setAbout(false)}>
          {(close) => <AboutScreen onDone={close} />}
        </Sheet>
      )}
    </main>
  );
}
