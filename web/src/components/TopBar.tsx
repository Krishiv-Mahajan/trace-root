import React, { useEffect, useState } from "react";
import { Menu } from "lucide-react";
import { getSystemHealth, checkHealth } from "../api/client";

interface TopBarProps {
  breadcrumb: string[];
  onOpenMenu?: () => void;
  isMenuOpen?: boolean;
}

interface StatusState {
  api: "ok" | "err" | "loading";
  core: "ok" | "warn" | "err" | "loading";
}

function useNow() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 1000);
    return () => clearInterval(id);
  }, []);
  return now;
}

export const TopBar: React.FC<TopBarProps> = ({ breadcrumb, onOpenMenu, isMenuOpen = false }) => {
  const [status, setStatus] = useState<StatusState>({ api: "loading", core: "loading" });
  const now = useNow();

  useEffect(() => {
    let mounted = true;
    const check = async () => {
      try {
        const sys = await getSystemHealth();
        if (!mounted) return;
        const apiOk = sys.components?.api?.status === "healthy";
        const coreStatus = sys.components?.core_engine?.status;
        setStatus({
          api: apiOk ? "ok" : "err",
          core: coreStatus === "healthy" ? "ok" : coreStatus === "degraded" ? "warn" : "err",
        });
      } catch {
        // Fallback to basic health probe if system health endpoint is unavailable
        try {
          const basic = await checkHealth();
          if (!mounted) return;
          const ok = basic.status === "ok" || basic.status === "healthy";
          setStatus({
            api: ok ? "ok" : "err",
            core: "warn", // Honestly warn that core telemetry is unavailable
          });
        } catch {
          if (mounted) setStatus({ api: "err", core: "err" });
        }
      }
    };
    check();
    const interval = setInterval(check, 15_000);
    return () => {
      mounted = false;
      clearInterval(interval);
    };
  }, []);

  const timeStr = now.toISOString().replace("T", " ").slice(0, 19);

  const apiLabel = status.api === "loading" ? "Checking" : status.api === "ok" ? "Connected" : "Unreachable";
  const coreLabel = status.core === "loading" ? "Checking" : status.core === "ok" ? "Healthy" : status.core === "warn" ? "Degraded" : "Unreachable";

  return (
    <header className="topbar" role="banner">
      <div className="topbar-left">
        {onOpenMenu && (
          <button
            type="button"
            className="topbar-menu-btn"
            onClick={onOpenMenu}
            aria-label="Open navigation menu"
            aria-expanded={isMenuOpen}
          >
            <Menu size={16} />
          </button>
        )}

        {/* Breadcrumbs */}
        <nav className="topbar-breadcrumb" aria-label="Breadcrumb">
          {breadcrumb.map((crumb, i) => (
            <React.Fragment key={i}>
              {i > 0 && <span className="topbar-breadcrumb-sep">/</span>}
              <span className={i === breadcrumb.length - 1 ? "topbar-breadcrumb-active" : ""}>
                {crumb}
              </span>
            </React.Fragment>
          ))}
        </nav>
      </div>

      {/* Right side: status indicators + clock + help */}
      <div className="topbar-right">
        <div className="topbar-status-pill" aria-label={`API status: ${apiLabel}`}>
          <span className={`topbar-status-dot ${status.api === "ok" ? "ok" : status.api === "loading" ? "warn" : "err"}`} />
          <span className="topbar-status-label">API</span>
          <span className="topbar-status-value">{apiLabel}</span>
        </div>

        <div className="topbar-status-pill" aria-label={`Core Engine status: ${coreLabel}`}>
          <span className={`topbar-status-dot ${status.core === "ok" ? "ok" : status.core === "warn" ? "warn" : "err"}`} />
          <span className="topbar-status-label">Engine</span>
          <span className="topbar-status-value">{coreLabel}</span>
        </div>

        <div className="topbar-time" aria-label="Current time">
          {timeStr} UTC
        </div>

        <button
          type="button"
          className="topbar-help"
          aria-label="Help"
          title="Documentation and help"
        >
          ?
        </button>
      </div>
    </header>
  );
};
