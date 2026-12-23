export function Switch({ on, label, flip }: { on: boolean; label: string; flip: () => void }) {
  return (
    <button className="sw" role="switch" aria-checked={on} aria-label={label} onClick={flip}>
      <i />
    </button>
  );
}

export function Stepper({ text, less, more, lessLabel = "Less", moreLabel = "More" }: { text: string; less: () => void; more: () => void; lessLabel?: string; moreLabel?: string }) {
  return (
    <span className="step">
      <button onClick={less} aria-label={lessLabel}>−</button>
      <b>{text}</b>
      <button onClick={more} aria-label={moreLabel}>+</button>
    </span>
  );
}
