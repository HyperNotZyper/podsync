import { render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App, { type ScreenName } from "../src/App";
import { createMockBackend, type MockOptions } from "../src/dev/demoBackend";
import { setBackend } from "../src/lib/backend";
import { startApp } from "../src/lib/store";

/** Renders the app on a screen with the demo backend and a started store. */
export async function renderApp(screen: ScreenName = "home", options: MockOptions = {}) {
  const mock = createMockBackend(options);
  setBackend(mock);
  await startApp();
  const user = userEvent.setup();
  const view = render(<App initialScreen={screen} autoStart={false} />);
  return { ...view, mock, user };
}
