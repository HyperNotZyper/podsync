import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "./render";

function row(title: string) {
  const button = screen.getByRole("button", { name: title });
  const li = button.closest("li");
  if (!li) throw new Error(`No row for ${title}`);
  return within(li);
}

describe("Sync Music", () => {
  it("lists the albums with their state", async () => {
    await renderApp("sync");
    expect(await screen.findByRole("button", { name: "High Times" })).toBeInTheDocument();
    expect(row("Discovery").getByRole("button", { name: "Remove" })).toBeInTheDocument();
    expect(row("High Times").getByRole("button", { name: "Fix" })).toBeInTheDocument();
    expect(row("High Times").getByRole("button", { name: "Add" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Add albums to sync them.");
  });

  it("previews, syncs and offers to eject", async () => {
    const { user, mock } = await renderApp("sync");
    // The notice about new albums has its own Sync button; this test uses the action bar's.
    await user.click(await screen.findByRole("button", { name: "Dismiss" }));
    await user.click(row(await titleOf("Come Away with Me")).getByRole("button", { name: "Add" }));
    expect(screen.getByRole("status")).toHaveTextContent(/1 album · /);

    await user.click(screen.getByRole("button", { name: "Sync" }));
    const sheet = await screen.findByRole("dialog");
    expect(await within(sheet).findByText("Ready to sync")).toBeInTheDocument();
    expect(mock.calls.some((c) => c.command === "run_sync")).toBe(false);
    expect(mock.calls.find((c) => c.command === "plan_sync")?.args.albumIds).toEqual(["src-norah"]);

    await user.click(within(sheet).getByRole("button", { name: "Sync" }));
    expect(await within(sheet).findByText("Sync finished")).toBeInTheDocument();
    expect(within(sheet).getByText("2 of 2", { exact: false })).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Eject safely" })).toBeInTheDocument();
  });

  it("shows only albums with problems under Issues", async () => {
    const { user } = await renderApp("sync");
    await screen.findByRole("button", { name: "High Times" });
    await user.click(screen.getByRole("button", { name: /^Issues/ }));
    expect(screen.getByRole("button", { name: "High Times" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Discovery" })).not.toBeInTheDocument();
  });

  it("searches", async () => {
    const { user } = await renderApp("sync");
    await screen.findByRole("button", { name: "High Times" });
    await user.type(screen.getByRole("searchbox", { name: "Search" }), "daft");
    expect(screen.getByRole("button", { name: "Discovery" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "High Times" })).not.toBeInTheDocument();
  });
});

async function titleOf(title: string) {
  await screen.findByRole("button", { name: title });
  return title;
}
