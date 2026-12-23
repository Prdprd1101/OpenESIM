import React, { useEffect, useMemo, useRef } from "react";
import type { EngineCapabilities, LintDiagnostic } from "../bridge/engine_client";
import type { McuBlock } from "../types/schema";

interface CodeEditorPanelProps {
  mcuBlock: McuBlock | null;
  code: string;
  onChangeCode: (nextCode: string) => void;
  diagnostics: LintDiagnostic[];
  focusLine: number | null;
  capabilities: EngineCapabilities | null;
  onOpenInVscode: (filePath: string) => void;
  onReloadFromDisk: (filePath: string) => void;
  onSaveFile: (filePath: string, content: string) => void;
  onToggleBundleMode: () => void;
  onCreateExternalFile: (relPath: string, board: string) => void;
}

export const CodeEditorPanel: React.FC<CodeEditorPanelProps> = ({
  mcuBlock,
  code,
  onChangeCode,
  diagnostics,
  focusLine,
  capabilities,
  onOpenInVscode,
  onReloadFromDisk,
  onSaveFile,
  onToggleBundleMode,
  onCreateExternalFile,
}) => {
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const gutterRef = useRef<HTMLDivElement | null>(null);

  const compileErrors = useMemo(
    () => diagnostics.filter((d) => d.code === "MCU_COMPILE_ERROR"),
    [diagnostics],
  );

  const errorByLine = useMemo(() => {
    const map = new Map<number, string>();
    for (const d of compileErrors) {
      if (typeof d.line === "number" && d.line > 0) {
        map.set(d.line, d.message);
      }
    }
    return map;
  }, [compileErrors]);

  const lines = useMemo(() => code.split("\n"), [code]);
  const isExternal = Boolean(mcuBlock?.firmware);
  const firmwarePath = mcuBlock?.firmware ?? "firmware/buck_pid.cpp";
  const showWebBanner = capabilities !== null && !capabilities.localCppCompiler;

  // Jump caret & scroll to compile error line when requested
  useEffect(() => {
    if (!focusLine || !textareaRef.current) return;
    const ta = textareaRef.current;
    const targetIdx = Math.max(0, Math.min(lines.length - 1, focusLine - 1));
    let charOffset = 0;
    for (let i = 0; i < targetIdx; i++) {
      charOffset += lines[i].length + 1;
    }
    ta.focus();
    ta.setSelectionRange(charOffset, charOffset + (lines[targetIdx]?.length ?? 0));
    const lineHeight = 16;
    ta.scrollTop = Math.max(0, targetIdx * lineHeight - 60);
    if (gutterRef.current) {
      gutterRef.current.scrollTop = ta.scrollTop;
    }
  }, [focusLine, lines]);

  return (
    <div className="code-panel">
      {showWebBanner && mcuBlock && (
        <div className="code-cap-banner">
          Web mode: Local C++ compiler unavailable. Open this project in OpenESIM Desktop App to compile and run Arduino/STM32 SIL firmware.
        </div>
      )}

      {!mcuBlock ? (
        <div className="code-empty-state">
          <strong>No MCU block in active schematic</strong>
          <span>Place an MCU block from the Library Browser or Bottom Element Bar to edit firmware.</span>
        </div>
      ) : (
        <>
          <div className="code-toolbar">
            <span className="code-mode-tag" title={isExternal ? firmwarePath : "Embedded inside .esim.json"}>
              {isExternal ? `External: ${firmwarePath}` : "Embedded Single-File"}
            </span>
            <div className="code-toolbar-btns">
              {isExternal ? (
                <>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Open firmware file in VS Code"
                    onClick={() => onOpenInVscode(firmwarePath)}
                  >
                    Open in VS Code
                  </button>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Reload latest content from disk"
                    onClick={() => onReloadFromDisk(firmwarePath)}
                  >
                    Reload from Disk
                  </button>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Save firmware file to disk"
                    onClick={() => onSaveFile(firmwarePath, code)}
                  >
                    Save File
                  </button>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Embed firmware code directly into .esim.json"
                    onClick={onToggleBundleMode}
                  >
                    Bundle into .esim.json
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Extract embedded code to external .cpp file for VS Code"
                    onClick={() => onToggleBundleMode()}
                  >
                    Extract to External .cpp
                  </button>
                  <button
                    type="button"
                    className="cad-btn"
                    title="Create new template .cpp file"
                    onClick={() => onCreateExternalFile("firmware/buck_pid.cpp", mcuBlock.board ?? "arduino_uno")}
                  >
                    Create External .cpp
                  </button>
                </>
              )}
            </div>
          </div>

          <div className="code-editor-wrap">
            <div className="code-gutter" ref={gutterRef}>
              {lines.map((_, idx) => {
                const lineNo = idx + 1;
                const hasErr = errorByLine.has(lineNo);
                return (
                  <div
                    key={lineNo}
                    className={`code-ln ${hasErr ? "is-error" : ""} ${focusLine === lineNo ? "is-focus" : ""}`}
                    title={errorByLine.get(lineNo)}
                  >
                    {lineNo}
                  </div>
                );
              })}
            </div>
            <textarea
              ref={textareaRef}
              id="mcu-editor"
              wrap="off"
              spellCheck={false}
              value={code}
              onChange={(e) => onChangeCode(e.target.value)}
              onScroll={(e) => {
                if (gutterRef.current) {
                  gutterRef.current.scrollTop = e.currentTarget.scrollTop;
                }
              }}
            />
          </div>

          {compileErrors.length > 0 && (
            <div className="code-error-list">
              {compileErrors.map((err, idx) => (
                <div key={`${err.line ?? idx}-${idx}`} className="code-error-item">
                  <strong>Line {err.line ?? "?"}:</strong> {err.message}
                </div>
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
};
