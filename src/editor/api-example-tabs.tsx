import { useRef, useState, type ReactNode } from "react";

export interface ApiExampleSection {
  id: string;
  label: string;
  content: ReactNode;
}

export function ApiExampleTabs({
  sections,
  ready,
  children,
}: {
  sections: ApiExampleSection[];
  ready: boolean;
  children: ReactNode;
}) {
  const [active, setActive] = useState("health");
  const content = useRef<HTMLDivElement>(null);
  const select = (id: string) => {
    setActive(id);
    content.current?.scrollTo(0, 0);
  };
  return (
    <div className="api-layout">
      <div
        className="api-tabs"
        role="tablist"
        aria-label="API 示例分类"
        aria-orientation="vertical"
      >
        {sections.map((section, index) => (
          <button
            key={section.id}
            id={`api-tab-${section.id}`}
            type="button"
            role="tab"
            aria-selected={active === section.id}
            aria-controls={`api-panel-${section.id}`}
            tabIndex={active === section.id ? 0 : -1}
            onClick={() => select(section.id)}
            onKeyDown={(event) => {
              let next = index;
              if (event.key === "ArrowDown") next = (index + 1) % sections.length;
              else if (event.key === "ArrowUp")
                next = (index - 1 + sections.length) % sections.length;
              else if (event.key === "Home") next = 0;
              else if (event.key === "End") next = sections.length - 1;
              else return;
              event.preventDefault();
              select(sections[next].id);
              document.getElementById(`api-tab-${sections[next].id}`)?.focus();
            }}
          >
            {section.label}
          </button>
        ))}
      </div>
      <div ref={content} className="dialog-body api-content">
        <div className="api-status">{children}</div>
        {sections.map((section) => (
          <section
            key={section.id}
            id={`api-panel-${section.id}`}
            className="api-panel"
            role="tabpanel"
            aria-labelledby={`api-tab-${section.id}`}
            tabIndex={0}
            hidden={active !== section.id}
          >
            {ready && section.content}
          </section>
        ))}
      </div>
    </div>
  );
}
