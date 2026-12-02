import React, { useEffect } from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter, MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import "./styles/globals.css";
import Nav from "./components/Nav";
import Home from "./pages/Home";
import Studio from "./pages/Studio";
import NovaEdit from "./pages/NovaEdit";
import TaskPage from "./pages/Task";
import History from "./pages/History";
import Repurpose from "./pages/Repurpose";
import YouTubeStudio from "./pages/YouTubeStudio";
import DesignSystem from "./pages/DesignSystem";
import { BrutalistToaster } from "./ui";
import { isTauri } from "./lib/tauri";

const INTERNAL_ROUTE_KEY = "framely_internal_route";

function RoutePersistence() {
  const location = useLocation();
  useEffect(() => {
    sessionStorage.setItem(INTERNAL_ROUTE_KEY, `${location.pathname}${location.search}`);
  }, [location.pathname, location.search]);
  return null;
}

function AppRoutes() {
  return (
    <>
      <RoutePersistence />
      <Nav />
      <Routes>
        <Route path="/" element={<Home />} />
        <Route path="/studio" element={<Studio />} />
        <Route path="/novaedit" element={<NovaEdit />} />
        <Route path="/repurpose" element={<Repurpose />} />
        <Route path="/youtube" element={<YouTubeStudio />} />
        <Route path="/task/:id" element={<TaskPage />} />
        <Route path="/history" element={<History />} />
        {import.meta.env.DEV && <Route path="/design" element={<DesignSystem />} />}
      </Routes>
      <BrutalistToaster />
    </>
  );
}

const initialRoute =
  `${window.location.pathname}${window.location.search}` !== "/"
    ? `${window.location.pathname}${window.location.search}`
    : sessionStorage.getItem(INTERNAL_ROUTE_KEY) || "/";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    {isTauri() ? (
      <MemoryRouter initialEntries={[initialRoute]}>
        <AppRoutes />
      </MemoryRouter>
    ) : (
      <BrowserRouter>
        <AppRoutes />
      </BrowserRouter>
    )}
  </React.StrictMode>
);
