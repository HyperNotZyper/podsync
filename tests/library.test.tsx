import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "./render";

describe("Library", () => {
  it("shows the albums on the iPod", async () => {
    await renderApp("library");
    const title = await screen.findByRole("button", { name: "Discovery" });
    const li = within(title.closest("li") as HTMLElement);
    expect(li.getByText(/Daft Punk · 2 songs/)).toBeInTheDocument();
    expect(li.getByText(/\/Music\/Discovery/)).toBeInTheDocument();
    expect(li.getByRole("button", { name: "Remove" })).toBeInTheDocument();
  });

  it("opens an album with its tracks", async () => {
    const { user } = await renderApp("library");
    await user.click(await screen.findByRole("button", { name: "Discovery" }));
    expect(await screen.findByText("One More Time")).toBeInTheDocument();
    expect(screen.getByText("Aerodynamic")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Choose other cover/ })).toBeInTheDocument();
  });

  it("lists the songs", async () => {
    const { user } = await renderApp("library");
    await screen.findByRole("button", { name: "Discovery" });
    const tabs = screen.getByRole("navigation", { name: "Library view" });
    await user.click(within(tabs).getByRole("button", { name: /^Songs/ }));
    expect(await screen.findByText("One More Time")).toBeInTheDocument();
  });

  it("asks before removing an album", async () => {
    const { user, mock } = await renderApp("library");
    const title = await screen.findByRole("button", { name: "Discovery" });
    await user.click(
      within(title.closest("li") as HTMLElement).getByRole("button", { name: "Remove" }),
    );
    const sheet = await screen.findByRole("dialog");
    expect(mock.calls.some((c) => c.command === "remove_ipod_album")).toBe(false);
    await user.click(within(sheet).getByRole("button", { name: "Remove" }));
    expect(mock.calls.find((c) => c.command === "remove_ipod_album")?.args).toEqual({
      albumId: "ipod-discovery",
    });
  });
});
