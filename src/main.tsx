import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";

async function render() {
  // In a plain browser (pnpm dev without Tauri) a demo backend fills the screens.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installDemoBackend } = await import("./dev/demoBackend");
    installDemoBackend();
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}

void render();
