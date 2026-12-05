import { useEffect, useRef, useState } from "react";
import { Link, useLocation } from "react-router-dom";
import { ChevronDown, Menu, X } from "lucide-react";

const TOOL_LINKS = [
  { to: "/tools/find-moments", label: "Find Moments" },
  { to: "/tools/game-clips", label: "Game Clips" },
  { to: "/tools/reframe", label: "Reframe" },
  { to: "/tools/captions", label: "Captions & Translate" },
  { to: "/tools/enhance", label: "Enhance" },
  { to: "/tools/repurpose", label: "Repurpose" },
];

export default function Nav() {
  const location = useLocation();
  const [toolsOpen, setToolsOpen] = useState(false);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [prevPathname, setPrevPathname] = useState(location.pathname);
  const dropdownRef = useRef<HTMLDivElement>(null);

  if (location.pathname !== prevPathname) {
    setPrevPathname(location.pathname);
    setToolsOpen(false);
    setMobileOpen(false);
  }

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setToolsOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setToolsOpen(false);
        setMobileOpen(false);
      }
    };
    document.addEventListener("mousedown", onDocClick);
    window.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      window.removeEventListener("keydown", onKey);
    };
  }, []);

  const isActive = (path: string) =>
    path === "/" ? location.pathname === "/" : location.pathname.startsWith(path);

  const toolsActive =
    location.pathname.startsWith("/tools") ||
    location.pathname.startsWith("/labs") ||
    ["/studio", "/novaedit", "/repurpose", "/youtube"].includes(location.pathname);

  const linkStyle = (active: boolean): React.CSSProperties => ({
    padding: "8px 14px",
    fontFamily: "var(--fr-font-heading)",
    fontWeight: 700,
    fontSize: "0.95rem",
    border: active ? "var(--fr-border-thin)" : "2px solid transparent",
    backgroundColor: active ? "var(--fr-pink)" : "transparent",
    color: "var(--fr-black)",
    boxShadow: active ? "var(--fr-shadow-sm)" : "none",
    display: "inline-flex",
    alignItems: "center",
    gap: "6px",
    minHeight: "40px",
    transition: "background-color var(--fr-transition)",
  });

  return (
    <header
      style={{
        position: "sticky",
        top: 0,
        zIndex: 200,
        backgroundColor: "var(--fr-cream)",
        borderBottom: "var(--fr-border)",
      }}
    >
      <nav
        aria-label="Primary"
        className="fr-container"
        style={{
          height: "72px",
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "16px",
        }}
      >
        <Link
          to="/"
          aria-label="Framely Home"
          style={{ display: "inline-flex", alignItems: "center", gap: "10px", flexShrink: 0 }}
        >
          <img
            src="/brand/logo-full.png"
            alt="Framely"
            style={{ height: "42px", width: "auto", display: "block" }}
          />
        </Link>

        {/* Desktop links */}
        <div className="fr-nav-desktop">
          <Link to="/" style={linkStyle(isActive("/"))}>
            Home
          </Link>
          <Link to="/projects" style={linkStyle(isActive("/projects") || isActive("/history"))}>
            Projects
          </Link>

          <div ref={dropdownRef} style={{ position: "relative" }}>
            <button
              type="button"
              aria-expanded={toolsOpen}
              aria-haspopup="menu"
              onClick={() => setToolsOpen((o) => !o)}
              style={{
                ...linkStyle(toolsActive),
                cursor: "pointer",
              }}
            >
              <span>Tools</span>
              <ChevronDown size={16} aria-hidden="true" />
            </button>

            {toolsOpen && (
              <div
                role="menu"
                style={{
                  position: "absolute",
                  top: "calc(100% + 8px)",
                  left: 0,
                  minWidth: "230px",
                  backgroundColor: "var(--fr-cream)",
                  border: "var(--fr-border)",
                  boxShadow: "var(--fr-shadow)",
                  padding: "8px",
                  display: "flex",
                  flexDirection: "column",
                  gap: "4px",
                  zIndex: 300,
                }}
              >
                {TOOL_LINKS.map((item) => (
                  <Link
                    key={item.to}
                    to={item.to}
                    role="menuitem"
                    style={{
                      padding: "10px 12px",
                      fontFamily: "var(--fr-font-heading)",
                      fontWeight: 700,
                      fontSize: "0.9rem",
                      backgroundColor: isActive(item.to) ? "var(--fr-pink)" : "transparent",
                      color: "var(--fr-black)",
                      border: isActive(item.to) ? "var(--fr-border-thin)" : "2px solid transparent",
                    }}
                  >
                    {item.label}
                  </Link>
                ))}
                <div style={{ height: "2px", backgroundColor: "var(--fr-black)", margin: "4px 0" }} />
                <Link
                  to="/labs"
                  role="menuitem"
                  style={{
                    padding: "10px 12px",
                    fontFamily: "var(--fr-font-heading)",
                    fontWeight: 700,
                    fontSize: "0.9rem",
                    backgroundColor: isActive("/labs") ? "var(--fr-pink)" : "var(--fr-cream-2)",
                    color: "var(--fr-black)",
                    border: "var(--fr-border-thin)",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                  }}
                >
                  <span>Labs</span>
                  <span style={{ fontSize: "0.7rem", textTransform: "uppercase" }}>Beta</span>
                </Link>
              </div>
            )}
          </div>

          <Link to="/publish" style={linkStyle(isActive("/publish"))}>
            Publish
          </Link>
          <Link to="/settings" style={linkStyle(isActive("/settings"))}>
            Settings
          </Link>
        </div>

        {/* Mobile menu button */}
        <button
          type="button"
          className="fr-nav-mobile-btn fr-brutal-btn fr-btn-secondary"
          aria-label={mobileOpen ? "Close menu" : "Open menu"}
          aria-expanded={mobileOpen}
          onClick={() => setMobileOpen((o) => !o)}
          style={{ padding: "8px", minHeight: "44px", minWidth: "44px" }}
        >
          {mobileOpen ? <X size={20} /> : <Menu size={20} />}
        </button>
      </nav>

      {/* Mobile drawer */}
      {mobileOpen && (
        <div
          className="fr-nav-mobile-drawer"
          style={{
            borderTop: "var(--fr-border)",
            backgroundColor: "var(--fr-cream-2)",
            padding: "16px",
            display: "flex",
            flexDirection: "column",
            gap: "8px",
          }}
        >
          <Link to="/" style={linkStyle(isActive("/"))}>Home</Link>
          <Link to="/projects" style={linkStyle(isActive("/projects"))}>Projects</Link>
          <Link to="/publish" style={linkStyle(isActive("/publish"))}>Publish</Link>
          <Link to="/settings" style={linkStyle(isActive("/settings"))}>Settings</Link>
          <div style={{ height: "2px", backgroundColor: "var(--fr-black)", margin: "4px 0" }} />
          <span className="fr-eyebrow">Tools</span>
          {TOOL_LINKS.map((item) => (
            <Link key={item.to} to={item.to} style={linkStyle(isActive(item.to))}>
              {item.label}
            </Link>
          ))}
          <Link to="/labs" style={linkStyle(isActive("/labs"))}>Labs (Beta)</Link>
        </div>
      )}
    </header>
  );
}
