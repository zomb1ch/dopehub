import type { CalloutBlock, ListBlock, PanelBlock, StatsBlock, TextBlock } from "../types";
import { Icon } from "../icons";

function isStats(block: PanelBlock): block is StatsBlock {
  return block.type === "stats" && Array.isArray((block as StatsBlock).items);
}

function isList(block: PanelBlock): block is ListBlock {
  return block.type === "list" && Array.isArray((block as ListBlock).items);
}

function isText(block: PanelBlock): block is TextBlock {
  return block.type === "text" && typeof (block as TextBlock).text === "string";
}

function isCallout(block: PanelBlock): block is CalloutBlock {
  return block.type === "callout" && typeof (block as CalloutBlock).text === "string";
}

const CALLOUT_META: Record<string, { icon: string; className: string }> = {
  info: { icon: "info", className: "callout-info" },
  success: { icon: "check-circle", className: "callout-success" },
  warning: { icon: "triangle-alert", className: "callout-warning" },
  danger: { icon: "alert", className: "callout-danger" },
};

export function PanelBlocks({ blocks }: { blocks: PanelBlock[] }) {
  return (
    <div className="panel-blocks">
      {blocks.map((block, index) => {
        if (isStats(block)) {
          return (
            <div key={index} className="panel-stats">
              {block.items.map((item, itemIndex) => (
                <div key={`${item.label}-${itemIndex}`} className="stat-tile">
                  <span className="stat-label">{item.label}</span>
                  <strong className="stat-value">{item.value}</strong>
                  {item.hint ? <span className="stat-hint">{item.hint}</span> : null}
                </div>
              ))}
            </div>
          );
        }
        if (isList(block)) {
          return (
            <section key={index} className="panel-card panel-list-card">
              {block.title ? <h4>{block.title}</h4> : null}
              {block.items.length === 0 ? (
                <p className="panel-empty-text">{block.empty || "Пока пусто."}</p>
              ) : (
                <ul className="panel-list">
                  {block.items.map((item, itemIndex) => (
                    <li key={itemIndex}>
                      <div className="panel-list-main">
                        <span className="panel-list-title">{item.title}</span>
                        {item.subtitle ? <span className="panel-list-subtitle">{item.subtitle}</span> : null}
                      </div>
                      {item.badge ? <span className="badge-soft">{item.badge}</span> : null}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          );
        }
        if (isText(block)) {
          return (
            <section key={index} className="panel-card panel-text-card">
              {block.title ? <h4>{block.title}</h4> : null}
              <p className="panel-paragraph">{block.text}</p>
            </section>
          );
        }
        if (isCallout(block)) {
          const meta = CALLOUT_META[block.tone ?? "info"] ?? CALLOUT_META.info;
          return (
            <div key={index} className={`panel-callout ${meta.className}`}>
              <div className="panel-callout-icon">
                <Icon name={meta.icon} size={18} />
              </div>
              <div>
                {block.title ? <strong>{block.title}</strong> : null}
                <p>{block.text}</p>
              </div>
            </div>
          );
        }
        return null;
      })}
    </div>
  );
}
