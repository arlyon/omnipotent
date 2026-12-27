'use client';

import { useState } from 'react';
import boards from '../public/boards/boards.json';
import './bom.css';

type Part = (typeof boards)[number]['parts'][number];
const drawings = [
  ['schematic.pdf', 'Schematic PDF'],
  ['schematic.svg', 'Schematic SVG'],
  ['board.html', 'Interactive PCB ↗'],
  ['bom.csv', 'Full BOM CSV'],
  ['positions.csv', 'Placements'],
  ['outline.step', 'Board outline STEP'],
  ['erc.json', 'ERC report'],
  ['drc.json', 'DRC report'],
];
const collator = new Intl.Collator('en', { numeric: true });

export default function Bom() {
  const [board, setBoard] = useState(boards[0]);
  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState('all');
  const [order, setOrder] = useState('ref');
  const [selected, setSelected] = useState<Part>();
  const [side, setSide] = useState('F');
  const base = `/docs/boards/${board.slug}/`;
  const matches = board.parts
    .filter((p) => {
      const text = [p.ref, p.value, p.footprint, p.manufacturer, p.mpn].join(' ').toLowerCase();
      if (
        !query
          .trim()
          .toLowerCase()
          .split(/\s+/)
          .every((t) => text.includes(t))
      )
        return false;
      if (filter === 'dnp') return !!p.dnp;
      if (filter === 'order') return !p.dnp && p.mpn && p.manufacturer;
      return filter === 'all' || p.ref.startsWith(filter);
    })
    .sort((a, b) => collator.compare(order === 'ref' ? a.ref : a.value, order === 'ref' ? b.ref : b.value));
  const active = matches.find((p) => p.ref === selected?.ref) ?? matches[0];
  const face = active?.side ?? side;
  function chooseFace(next: string) {
    setQuery('');
    setFilter('all');
    setSide(next);
    setSelected(board.parts.find((p) => p.side === next));
  }
  return (
    <section className="bom" aria-label="Board explorer">
      <div className="board-tabs">
        {boards.map((b) => (
          <button
            key={b.slug}
            aria-pressed={b.slug === board.slug}
            onClick={() => {
              setBoard(b);
              setSelected(undefined);
              setQuery('');
              setFilter('all');
              setSide('F');
            }}
          >
            {b.name}
          </button>
        ))}
      </div>
      <div className="bom-drawing">
        <div className="bom-actions">
          <span>
            {board.parts.length} references · {board.parts.filter((p) => p.dnp).length} DNP
          </span>
          <div>
            {['F', 'B'].map((layer) => (
              <button
                key={layer}
                aria-pressed={face === layer}
                disabled={!board.parts.some((p) => p.side === layer)}
                onClick={() => chooseFace(layer)}
              >
                {layer === 'F' ? 'Front' : 'Back'}
              </button>
            ))}
          </div>
        </div>
        <div className="bom-stage">
          <div className="pcb" key={`${board.slug}-${face}`} style={{ width: `${board.ratio * 260}px` }}>
            <img
              src={`${base}${face}.svg`}
              alt={`${board.name} ${face === 'F' ? 'front' : 'back'} copper, viewed from above`}
            />
            {active && <span className="marker" style={{ left: `${active.x}%`, top: `${active.y}%` }} />}
          </div>
        </div>
        <div className="part-details" aria-live="polite">
          {active ? (
            <>
              <div>
                <b>{active.ref}</b> {active.value} {active.dnp && <strong>· DNP</strong>}
              </div>
              <div>{active.footprint}</div>
              <div>
                {active.manufacturer} {active.mpn || 'No order code recorded'}{' '}
                {active.datasheet.startsWith('https://') && (
                  <a href={active.datasheet} target="_blank" rel="noreferrer">
                    Manufacturer reference ↗
                  </a>
                )}
              </div>
            </>
          ) : (
            'No matches. Try a different part or clear the filter.'
          )}
        </div>
      </div>
      <div className="bom-tools">
        <input
          type="search"
          placeholder="Filter by reference, part or footprint"
          aria-label="Filter parts"
          value={query}
          onChange={(event) => {
            setSelected(undefined);
            setQuery(event.target.value);
          }}
        />
        <select
          aria-label="Component filter"
          value={filter}
          onChange={(event) => {
            setSelected(undefined);
            setFilter(event.target.value);
          }}
        >
          <option value="all">All parts</option>
          <option value="order">With order code</option>
          <option value="dnp">Do not populate</option>
          {Object.entries({
            C: 'Capacitors',
            D: 'Diodes and LEDs',
            J: 'Connectors',
            L: 'Inductors',
            Q: 'Transistors',
            R: 'Resistors',
            U: 'ICs and modules',
          }).map(
            ([prefix, label]) =>
              board.parts.some((p) => p.ref.startsWith(prefix)) && (
                <option key={prefix} value={prefix}>
                  {label}
                </option>
              ),
          )}
        </select>
        <select aria-label="Sort parts" value={order} onChange={(e) => setOrder(e.target.value)}>
          <option value="ref">By reference</option>
          <option value="value">By value</option>
        </select>
      </div>
      <div className="bom-list">
        <table aria-label="Schematic references">
          <thead>
            <tr>
              <th>Ref</th>
              <th>Value</th>
              <th>Side</th>
              <th>Qty</th>
            </tr>
          </thead>
          <tbody>
            {matches.map((p) => (
              <tr key={p.ref} data-active={active?.ref === p.ref} onClick={() => setSelected(p)}>
                <td>
                  <button aria-pressed={active?.ref === p.ref}>{p.ref}</button>
                </td>
                <td>
                  {p.value}
                  {p.dnp && <strong> · DNP</strong>}
                </td>
                <td>{p.side === 'F' ? 'Front' : 'Back'}</td>
                <td>{p.dnp ? 0 : p.units}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="board-files">
        {drawings.map(([file, label]) => (
          <a key={file} href={base + file} target="_blank" rel="noreferrer">
            {label}
          </a>
        ))}
      </div>
    </section>
  );
}
