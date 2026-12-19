import { KeyCap, CountdownRing, groupedCode, Panel } from "./Panel";

type CodePanelProps = {
  site: string;
  title: string;
  code?: { value: string; remaining: number; period: number };
  onFill: () => void;
  onClose: () => void;
};

export function CodePanel({ site, title, code, onFill, onClose }: CodePanelProps) {
  return (
    <Panel title={title} site={site} onClose={onClose}>
      <button
        type="button"
        className="card code-card"
        onClick={onFill}
        aria-busy={code === undefined}
      >
        <span className="code-card__value">
          {code === undefined ? null : groupedCode(code.value)}
        </span>
        {code === undefined ? null : (
          <>
            <CountdownRing remaining={code.remaining} period={code.period} size={18} />
            <span className="code-card__seconds">{Math.ceil(code.remaining)}</span>
          </>
        )}
        <KeyCap text="↩" />
      </button>
    </Panel>
  );
}
