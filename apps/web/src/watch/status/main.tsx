import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../watch.css";
import { StatusPage } from "./StatusPage";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <StatusPage />
    </StrictMode>,
  );
}
