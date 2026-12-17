import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { DEMO_VERSION } from "../src/dev/demoBackend";
import { renderApp } from "./render";

describe("Home", () => {
  it("offers the three choices and the footer", async () => {
    await renderApp();
    expect(screen.getByRole("heading", { level: 1, name: "PodSync" })).toBeInTheDocument();
    expect(screen.getByText("What would you like to do?")).toBeInTheDocument();
    expect(screen.getByText("Add albums from your library to your iPod.")).toBeInTheDocument();
    expect(screen.getByText("Fix albums, tags and covers on your iPod.")).toBeInTheDocument();
    expect(screen.getByText("Storage, health checks and safe eject.")).toBeInTheDocument();

    const footer = screen.getByRole("contentinfo");
    expect(await within(footer).findByText(`PodSync ${DEMO_VERSION}`)).toBeInTheDocument();
    expect(within(footer).getByRole("button", { name: /Sync Log/ })).toBeInTheDocument();
    expect(within(footer).getByRole("button", { name: /About/ })).toBeInTheDocument();
  });

  it("opens each screen and comes back", async () => {
    const { user } = await renderApp();
    for (const [choice, heading] of [
      ["Sync Music", "Sync Music"],
      ["Library", "Library"],
      ["Device", "Device"],
    ] as const) {
      await user.click(screen.getByRole("button", { name: new RegExp(`^${choice}`) }));
      expect(await screen.findByRole("button", { name: /Home/ })).toBeInTheDocument();
      expect(document.body).toHaveTextContent(heading);
      await user.click(screen.getByRole("button", { name: /Home/ }));
      expect(await screen.findByText("What would you like to do?")).toBeInTheDocument();
    }
  });

  it("shows About with the origin of the design", async () => {
    const { user } = await renderApp();
    await user.click(screen.getByRole("button", { name: /About/ }));
    const link = await screen.findByRole("link", { name: /RepriseOS Installer/ });
    expect(link).toHaveAttribute("href", "https://github.com/RepriseOS/installer");
    expect((await screen.findAllByText(/GNU General Public License/i)).length).toBeGreaterThan(0);
    expect(
      screen.getByText(/not affiliated with or\s+endorsed by the RepriseOS project/),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Written by AI, tested and reviewed by the maintainer\. Use at your own risk and back up\s+your iPod\./,
      ),
    ).toBeInTheDocument();
    expect(screen.getByText(/Licence: GPL-3\.0\. PodSync is unofficial/)).toBeInTheDocument();
    expect(await screen.findByText(`Version ${DEMO_VERSION}`)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /RepriseOS extensions/ })).toHaveAttribute(
      "href",
      "https://github.com/RepriseOS/extensions",
    );
  });
});
