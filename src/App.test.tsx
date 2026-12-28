import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { App } from "./App";
import { bootstrap, saveTheme } from "./api";

vi.mock("./api");

beforeEach(() => {
  document.documentElement.dataset.theme = "dark";
  vi.mocked(bootstrap).mockResolvedValue({ theme: "dark", tiling: false });
  vi.mocked(saveTheme).mockResolvedValue();
});
afterEach(cleanup);

const openPreferences = () =>
  fireEvent.click(screen.getByRole("button", { name: "Preferências" }));

test("troca e salva o tema", async () => {
  render(<App />);
  openPreferences();
  expect(screen.getByRole<HTMLInputElement>("radio", { name: "Escuro" }).checked).toBe(true);
  fireEvent.click(screen.getByRole("radio", { name: "Claro" }));
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(saveTheme).toHaveBeenCalledWith("light");
});

test("avisa quando o tema não pôde ser salvo", async () => {
  vi.mocked(saveTheme).mockRejectedValue("disco cheio");
  render(<App />);
  openPreferences();
  fireEvent.click(screen.getByRole("radio", { name: "Claro" }));
  expect((await screen.findByRole("alert")).textContent).toContain("disco cheio");
});

test("esconde minimizar e maximizar em compositores tiling", async () => {
  vi.mocked(bootstrap).mockResolvedValue({ theme: "dark", tiling: true });
  const { rerender } = render(<App />);
  await vi.waitFor(() => expect(bootstrap).toHaveBeenCalled());
  rerender(<App />);
  expect(screen.queryByRole("button", { name: "Minimizar" })).toBeNull();
  expect(screen.getByRole("button", { name: "Fechar" })).toBeTruthy();
});

test("mostra minimizar e maximizar nos outros ambientes", async () => {
  render(<App />);
  expect(await screen.findByRole("button", { name: "Minimizar" })).toBeTruthy();
});
