import React, { useEffect } from "react";
import ReactDOM from "react-dom/client";
import { BrowserRouter, MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import "./styles/globals.css";
import Nav from "./components/Nav";
import Home from "./pages/Home";
import Projects from "./pages/Projects";
import Publish from "./pages/Publish";
import Settings from "./pages/Settings";
import Tools from "./pages/Tools";
import Labs from "./pages/Labs";
import TaskPage from "./pages/Task";
import ClipEditor from "./pages/ClipEditor";
import Studio from "./pages/Studio";
import NovaEdit from "./pages/NovaEdit";
import Repurpose from "./pages/Repurpose";
import YouTubeStudio from "./pages/YouTubeStudio";
import DesignSystem from "./pages/DesignSystem";
const SpikePreview = React.lazy(() => import("./pages/SpikePreview"));
const TimelineEditor = React.lazy(() => import("./pages/TimelineEditor"));
import GetStarted from "./pages/GetStarted";
import Showcases from "./pages/Showcases";
import Guides from "./pages/Guides";
import Faq from "./pages/Faq";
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
        <Route path="/projects" element={<Projects />} />
        <Route path="/history" element={<Projects />} />
        <Route path="/publish" element={<Publish />} />
        <Route path="/settings" element={<Settings />} />
        <Route path="/tools/:tool" element={<Tools />} />
        <Route path="/labs" element={<Labs />} />
        <Route path="/task/:id" element={<TaskPage />} />
        <Route path="/task/:id/edit/:clipId" element={<ClipEditor />} />
        <Route
          path="/task/:id/timeline/:clipId"
          element={
            <React.Suspense fallback={<div style={{ padding: 24 }}>Loading timeline editor...</div>}>
              <TimelineEditor />
            </React.Suspense>
          }
        />
        <Route path="/studio" element={<Studio />} />
        <Route path="/novaedit" element={<NovaEdit />} />
        <Route path="/repurpose" element={<Repurpose />} />
        <Route path="/youtube" element={<YouTubeStudio />} />
        <Route path="/get-started" element={<GetStarted />} />
        <Route path="/showcases" element={<Showcases />} />
        <Route path="/guides" element={<Guides />} />
        <Route path="/faq" element={<Faq />} />
        {import.meta.env.DEV && <Route path="/design" element={<DesignSystem />} />}
        {import.meta.env.DEV && (
          <Route
            path="/spike-preview"
            element={
              <React.Suspense fallback={<div style={{ padding: 24 }}>Loading preview...</div>}>
                <SpikePreview />
              </React.Suspense>
            }
          />
        )}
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
