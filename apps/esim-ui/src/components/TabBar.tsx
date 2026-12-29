import React from "react";
import type { CircuitDocument } from "../state/circuit_store";

interface TabBarProps {
  docs: CircuitDocument[];
  activeDocId: string;
  onSwitchDoc: (docId: string) => void;
  onCloseTab: (docId: string) => void;
  onNewTab: () => void;
}

export const TabBar: React.FC<TabBarProps> = ({
  docs,
  activeDocId,
  onSwitchDoc,
  onCloseTab,
  onNewTab,
}) => {
  return (
    <div id="tabbar">
      {docs.map((doc) => (
        <div
          key={doc.id}
          className={`doc-tab ${doc.id === activeDocId ? "active" : ""}`}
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
