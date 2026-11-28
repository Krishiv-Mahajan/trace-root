import React from "react";
import {
  Search,
  Database,
  GitBranch,
  Activity,
  Layers,
  ChevronRight,
  RefreshCw,
  X,
} from "lucide-react";
import { NavIcon } from "./NavIcon";

export type NavPage = "investigate" | "ps04" | "resources" | "dependencies" | "health";

interface SidebarProps {
  activePage: NavPage;
  onNavigate: (page: NavPage) => void;
  isOpen?: boolean;
  onClose?: () => void;
  workspaceId: string;
  clusterId: string;
  availableClusters?: string[];
  clustersData?: import("../types").ListClustersResponse | null;
  onWorkspaceChange: (ws: string) => void;
  onClusterChange: (cl: string) => void;
  onRefreshClusters?: () => void;
  userName: string;
}

const NAV_ITEMS: { id: NavPage; label: string; Icon: React.FC<{ size?: number }> }[] = [
  { id: "investigate",  label: "Investigate",     Icon: Search    },
  { id: "ps04",         label: "PS-04 Demo",      Icon: Layers    },
  { id: "resources",    label: "Resources",       Icon: Database  },
  { id: "dependencies", label: "Dependencies",    Icon: GitBranch },
  { id: "health",       label: "System Health",   Icon: Activity  },
];

// Known workspaces — populated from env or hardcoded fallback
const KNOWN_WORKSPACES = [
  { id: "00000000-0000-0000-0000-000000000001", label: "default (0000…0001)" },
  { id: "production",  label: "production"  },
  { id: "staging",     label: "staging"     },
  { id: "development", label: "development" },
];

export const Sidebar: React.FC<SidebarProps> = ({
  activePage,
  onNavigate,
  isOpen = false,
  onClose,
  workspaceId,
  clusterId,
  availableClusters,
  clustersData,
  onWorkspaceChange,
  onClusterChange,
  onRefreshClusters,
  userName,
}) => {
  const initials = userName ? userName[0].toUpperCase() : "?";
  const roleLabel = "admin";

  // Build cluster list prioritizing real cluster data from backend
  const clusters = clustersData?.clusters || [];
  const activeCluster = clusters.find((c) => c.active) || clusters[0];
  const selectedCluster = clusters.find((c) => c.name === clusterId);
  const currentCluster = selectedCluster || (clusterId ? null : activeCluster);

  return (
    <>
      {onClose && (
        <div
          className={`sidebar-backdrop${isOpen ? " open" : ""}`}
          onClick={onClose}
          aria-hidden="true"
        />
      )}

      <nav
        className={`sidebar${isOpen ? " open" : ""}`}
        aria-label="Application navigation"
      >
        {/* Logo */}
        <div className="sidebar-logo">
          <div className="sidebar-logo-mark" aria-hidden="true">
            <NavIcon size={17} />
          </div>
          <div className="sidebar-logo-text">
            <span className="sidebar-logo-name">Trace root</span>
            <span className="sidebar-logo-sub">Impact Analysis</span>
          </div>
          {onClose && (
            <button
              type="button"
              className="sidebar-close-btn"
              onClick={onClose}
              aria-label="Close navigation menu"
            >
              <X size={15} />
            </button>
          )}
        </div>

        {/* Navigation */}
        <div className="nav" role="list">
          {NAV_ITEMS.map(({ id, label, Icon }) => (
            <button
              key={id}
              role="listitem"
              className={`nav-item ${activePage === id ? "active" : ""}`}
              onClick={() => onNavigate(id)}
              aria-current={activePage === id ? "page" : undefined}
            >
              <Icon size={15} />
              <span>{label}</span>
            </button>
          ))}
        </div>

        {/* Workspace + Cluster selectors */}
        <div className="sidebar-bottom">
          <div className="sidebar-selector-group">
            <label className="sidebar-selector-label" htmlFor="workspace-select">
              Workspace
            </label>
            <select
              id="workspace-select"
              className="sidebar-select"
              value={workspaceId}
              onChange={(e) => onWorkspaceChange(e.target.value)}
            >
              {KNOWN_WORKSPACES.map((ws) => (
                <option key={ws.id} value={ws.id}>
                  {ws.label}
                </option>
              ))}
              {!KNOWN_WORKSPACES.find((w) => w.id === workspaceId) && (
                <option value={workspaceId}>{workspaceId}</option>
              )}
            </select>
          </div>

          <div className="sidebar-selector-group">
            <div className="sidebar-selector-header">
              <label className="sidebar-selector-label" htmlFor="cluster-select">
                Cluster
              </label>
              {onRefreshClusters && (
                <button
                  type="button"
                  className="sidebar-refresh-btn"
                  onClick={onRefreshClusters}
                  title="Refresh cluster status"
                  aria-label="Refresh cluster status"
                >
                  <RefreshCw size={11} />
                </button>
              )}
            </div>
            <select
              id="cluster-select"
              className="sidebar-select"
              value={clusterId}
              onChange={(e) => onClusterChange(e.target.value)}
            >
              <option value="">All clusters</option>
              {clusters.length > 0 ? (
                clusters.map((cl) => {
                  let suffix = "";
                  if (cl.status === "unreachable") suffix = " (offline)";
                  else if (cl.status === "pending_sync") suffix = " (pending sync)";
                  else if (cl.status === "connected_empty") suffix = " (0 resources)";
                  else if (cl.status === "connected_with_resources") suffix = ` (${cl.resource_count})`;
                  return (
                    <option key={cl.name} value={cl.name}>
                      {cl.name}{suffix}
                    </option>
                  );
                })
              ) : availableClusters && availableClusters.length > 0 ? (
                availableClusters.map((cl) => (
                  <option key={cl} value={cl}>
                    {cl}
                  </option>
                ))
              ) : null}
              {clusterId &&
                !clusters.some((c) => c.name === clusterId) &&
                (!availableClusters || !availableClusters.includes(clusterId)) && (
                  <option value={clusterId}>{clusterId}</option>
                )}
            </select>

            {/* Cluster Status Indicator */}
            <div className="sidebar-cluster-status">
              {!clustersData || !clustersData.configured || clustersData.status === "not_configured" ? (
                <span style={{ color: "var(--text-dim)", display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="sidebar-status-dot" style={{ background: "var(--text-dim)" }} />
                  No cluster configured
                </span>
              ) : currentCluster?.status === "unreachable" ? (
                <span
                  style={{ color: "var(--status-error)", display: "flex", alignItems: "center", gap: 6 }}
                  title={currentCluster.error || "Cluster unreachable"}
                >
                  <span className="sidebar-status-dot" style={{ background: "var(--status-error)" }} />
                  Unreachable
                </span>
              ) : currentCluster?.status === "pending_sync" ? (
                <span style={{ color: "var(--status-warn)", display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="sidebar-status-dot" style={{ background: "var(--status-warn)" }} />
                  Pending Sync
                </span>
              ) : currentCluster?.status === "connected_empty" ? (
                <span style={{ color: "var(--text-secondary)", display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="sidebar-status-dot" style={{ background: "var(--status-ok)" }} />
                  Connected (0 resources)
                </span>
              ) : (
                <span style={{ color: "var(--status-ok)", display: "flex", alignItems: "center", gap: 6 }}>
                  <span className="sidebar-status-dot" style={{ background: "var(--status-ok)" }} />
                  Connected ({currentCluster?.resource_count ?? 0} resources)
                </span>
              )}
            </div>
          </div>
        </div>

        {/* User profile */}
        <div className="sidebar-user" role="button" tabIndex={0} aria-label="User profile">
          <div className="user-avatar">{initials}</div>
          <div className="user-info">
            <span className="user-name">{userName || "unknown"}</span>
            <span className="user-role">{roleLabel}</span>
          </div>
          <ChevronRight size={13} style={{ color: "var(--text-dim)", flexShrink: 0 }} />
        </div>
      </nav>
    </>
  );
};
