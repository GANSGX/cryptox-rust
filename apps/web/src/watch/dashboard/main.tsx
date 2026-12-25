import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../watch.css";
import { DashboardPage } from "./DashboardPage";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(
    <StrictMode>
      <DashboardPage />
    </StrictMode>,
  );
}
