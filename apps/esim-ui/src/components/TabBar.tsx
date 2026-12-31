import React from "react";
import type { CircuitDocument } from "../state/circuit_store";

interface TabBarProps {
  docs: CircuitDocument[];
  activeDocId: string;
  showHome: boolean;
  onShowHome: () => void;
  onSwitchDoc: (docId: string) => void;
  onCloseTab: (docId: string) => void;
  onNewTab: () => void;
}

export const TabBar: React.FC<TabBarProps> = ({
  docs,
  activeDocId,
  showHome,
  onShowHome,
  onSwitchDoc,
  onCloseTab,
  onNewTab,
}) => {
  return (
    <div id="tabbar">
      <button
        id="btn-home"
        type="button"
        className={`doc-tab doc-tab-home ${showHome ? "active" : ""}`}
        title="Home"
        onClick={onShowHome}
      >
        <svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
          <path d="M2.5 7.5L8 2.5l5.5 5" />
          <path d="M4 7v6h3v-3.5h2V13h3V7" />
        </svg>
        <span>Home</span>
      </button>
      {docs.map((doc) => (
        <div
          key={doc.id}
          className={`doc-tab ${!showHome && doc.id === activeDocId ? "active" : ""}`}
          onClick={() => onSwitchDoc(doc.id)}
          onMouseDown={(e) => {
            if (e.button === 1) {
              e.preventDefault();
              onCloseTab(doc.id);
            }
          }}
        >
          <span>
            {doc.fileName}
            {doc.dirty ? "*" : ""}
          </span>
          <button
            type="button"
            className="doc-tab-close"
            title={`Close ${doc.fileName}`}
            onClick={(e) => {
              e.stopPropagation();
              onCloseTab(doc.id);
            }}
          >
            ×
          </button>
        </div>
      ))}
      <button
        type="button"
        className="doc-tab-add"
        title="New Schematic Tab (Ctrl+N)"
        onClick={onNewTab}
      >
        +
      </button>
    </div>
  );
};
