'use strict';
// Small signs on a grid of 24, drawn as lines. A sign is one path.
const SYMBOLS = {
  cooler: 'M12 2v20M3.5 7l17 10M20.5 7l-17 10M9.5 3.5L12 6l2.5-2.5M9.5 20.5L12 18l2.5 2.5',
  countermeasure: 'M12 21v-7M12 14L5 6M12 14l7-8M12 14V3M8.5 14L3 12M15.5 14l5.5-2',
  door: 'M6 21V3h12v18M4 21h16M12 3v18M9.5 12h.5M14 12h.5',
  engine: 'M7 3h10l-2 8H9zM9 11l-3 4h12l-3-4M9 18v3M12 18v4M15 18v3',
  fuel: 'M5 21V4h9v17zM5 10h9M14 8h3l2 2v7a1.5 1.5 0 0 1-3 0v-3h-2',
  gear: 'M4 5h16M9 5l3 9 3-9M12 14v2M12 19m-3 0a3 3 0 1 0 6 0a3 3 0 1 0-6 0',
  gun: 'M4 9h9v6H4zM13 10.5h8M13 13.5h8M7 15v4',
  heat: 'M10 13V4.5a2 2 0 0 1 4 0V13a4.5 4.5 0 1 1-4 0zM12 9v8',
  hull: 'M12 2l3 7 6 5v3l-6-1-1 5h-4l-1-5-6 1v-3l6-5z',
  lifesupport: 'M3 12h4l2.5-6 4 12 2.5-6h5',
  missile: 'M12 2l2.5 4v10h-5V6zM9.5 12L6 17v3l3.5-2M14.5 12l3.5 5v3l-3.5-2M12 19v3',
  person: 'M12 7m-3.5 0a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0M5 21v-3a5 5 0 0 1 5-5h4a5 5 0 0 1 5 5v3',
  power: 'M13 2L5 13.5h6L10 22l9-12h-6.5z',
  quantum: 'M2 12h5M17 12h5M12 5l5 7-5 7-5-7zM12 1.5v3.5M12 19v3.5',
  radar: 'M12 21a9 9 0 1 1 9-9M12 16.5a4.5 4.5 0 1 1 4.5-4.5M12 12l8 8',
  salvage: 'M4 4h9l-2 4H6zM8.5 8v4M4 15l5-2 4 3 7-2M4 20l5-2 4 3 7-2',
  seat: 'M7 3h6l1 10H8zM8 13l-1 4h11M12 17v4M8 21h8',
  shield: 'M12 2.5l8 3v6c0 5-3.3 8.3-8 10-4.7-1.7-8-5-8-10v-6z',
  signature: 'M12 12m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7.5 7.5a6.4 6.4 0 0 0 0 9M16.5 7.5a6.4 6.4 0 0 1 0 9M4.5 4.5a10.6 10.6 0 0 0 0 15M19.5 4.5a10.6 10.6 0 0 1 0 15',
  target: 'M12 12m-7 0a7 7 0 1 0 14 0a7 7 0 1 0-14 0M12 2v6M12 16v6M2 12h6M16 12h6',
  turret: 'M4 19h16M6 19a6 6 0 0 1 12 0M12 13V9M9.5 12V4M14.5 12V4',
  warning: 'M12 3l10 18H2zM12 9.5v5.5M12 17.5v1'
};
