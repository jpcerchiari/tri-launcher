import "@fontsource-variable/archivo/wdth.css";
import "./styles.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { uiReady } from "./api";
import { App } from "./App";
import { Overlay } from "./Overlay";

// A mesma página serve a janela e o painel sobre o jogo.
const overlay = location.search === "?overlay";
if (overlay) document.documentElement.classList.add("overlay");

createRoot(document.getElementById("root")!).render(
  <StrictMode>{overlay ? <Overlay /> : <App />}</StrictMode>,
);

// O segundo quadro só chega depois que o primeiro foi desenhado.
if (!overlay) requestAnimationFrame(() => requestAnimationFrame(() => void uiReady()));
