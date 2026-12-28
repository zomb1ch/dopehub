import { invoke } from "../api";
import { BrandMark, Minus, Square, X } from "../icons";

export function TitleBar({ section }: { section: string }) {
  const windowAction = (action: "minimize" | "maximize" | "close" | "drag") => {
    void invoke("window", { action }).catch(() => undefined);
  };
  return (
    <header
      className="titlebar"
      onMouseDown={(event) => {
        if (event.button !== 0) return;
        const target = event.target as HTMLElement;
        if (target.closest("button, a, input")) return;
        windowAction(event.detail === 2 ? "maximize" : "drag");
      }}
    >
      <div className="titlebar-brand">
        <BrandMark size={23} />
        <span className="titlebar-name">DopeHub</span>
        <span className="titlebar-tag">MODULAR HUB</span>
      </div>
      <div className="titlebar-section">{section}</div>
      <div className="titlebar-controls">
        <button type="button" className="titlebar-button" aria-label="Свернуть окно" title="Свернуть окно" onClick={() => windowAction("minimize")}>
          <Minus size={15} />
        </button>
        <button type="button" className="titlebar-button" aria-label="Развернуть окно" title="Развернуть окно" onClick={() => windowAction("maximize")}>
          <Square size={12} />
        </button>
        <button
          type="button"
          className="titlebar-button titlebar-close"
          aria-label="Закрыть окно в трей"
          title="Закрыть окно — DopeHub останется в трее"
          onClick={() => windowAction("close")}
        >
          <X size={16} />
        </button>
      </div>
    </header>
  );
}
