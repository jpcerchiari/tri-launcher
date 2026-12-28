import "@fontsource-variable/inter";
import "./styles.css";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { uiReady } from "./api";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

// O segundo quadro só chega depois que o primeiro foi desenhado.
requestAnimationFrame(() => requestAnimationFrame(() => void uiReady()));
