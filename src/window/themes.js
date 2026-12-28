// Colours are guesses, not official. Green is the same in all of them and means: somebody can see you.
const T = (name, bg, ink, dim, frame, line, head, main, mainInk, btn, jaw, hot, mark, more) => ({ name, bg, ink, dim, frame, line, head, main, mainInk, btn, jaw, hot, mark, round: '0px', trim: main, ...more });
const hazard = (c, d) => `repeating-linear-gradient(-45deg, ${c} 0 10px, ${d} 10px 20px)`;
const NEUTRAL = T('On foot', '#131416', '#eceded', '#a9acb0', '#7c8086', '#3f4348', '#34383d', '#d9dcdf', '#131416', '#25282c', '#2e3237', '#f7dfae', '#a9acb0', { trim: '#7c8086' });
const ALIEN = { round: '12px 2px', trim: 'linear-gradient(90deg, #8246d8, #5be3e0)' }, alien = (name) => T(name, '#120c1c', '#f0e8ff', '#b3a3cf', '#8a5bd6', '#43306b', '#3a2268', '#8246d8', '#ffffff', '#22173a', '#341f5e', '#5be3e0', '#5bc9d6', ALIEN);
const MAKERS = {
  DRAK: T('Drake', '#15100a', '#f7ebdc', '#bda588', '#c0701f', '#5a3d1e', '#6b3a0c', '#ee7d1a', '#160b00', '#2f2114', '#4a2c10', '#ffe08a', '#d98a45', { trim: hazard('#ee7d1a', '#15100a') }),
  ORIG: T('Origin', '#10151b', '#f7fbff', '#a9b8c7', '#dfe9f2', '#3d4c5b', '#26333f', '#f4f9fd', '#10202e', '#1d2833', '#2b3946', '#a5d8ff', '#8fb6d6', { round: '9px' }),
  RSI: T('RSI', '#0a1020', '#e6efff', '#9db1d6', '#3f74d1', '#24406f', '#163469', '#2a6ade', '#ffffff', '#14233f', '#1a315e', '#8fd0ff', '#6c9df0'),
  AEGS: T('Aegis', '#0a1416', '#dff0ef', '#93b3b4', '#3f8187', '#234a4e', '#17454b', '#24757f', '#ffffff', '#12282b', '#17393d', '#b8f1f0', '#62a9ae'),
  ANVL: T('Anvil', '#11130c', '#eef0e0', '#abb095', '#7d8455', '#434828', '#3c4223', '#a3ad6b', '#12140a', '#242817', '#333919', '#f3e7a1', '#a3ad6b'),
  CRUS: T('Crusader', '#0f1822', '#eef7ff', '#a3bccf', '#7fb6da', '#33506a', '#21425e', '#9bd3f5', '#0b1c2a', '#1b2c3c', '#264660', '#ffffff', '#7fb6da', { round: '4px' }),
  MISC: T('MISC', '#0d1413', '#e8f3f1', '#9fb5b1', '#2b9c90', '#2f4a46', '#29403d', '#1bb5a6', '#04140f', '#1b2927', '#243d39', '#ffb27a', '#58c4b8', { round: '3px' }),
  ARGO: T('Argo', '#141308', '#f6f3df', '#b9b390', '#c4a80e', '#55491a', '#5a4c08', '#f5cf12', '#171400', '#2b2813', '#463c0b', '#fff6b8', '#d8bd3c', { trim: hazard('#f5cf12', '#141308') }),
  MRAI: T('Mirai', '#180b14', '#ffe9f5', '#c79db5', '#d63f8c', '#5e2745', '#5c1a3d', '#cc2878', '#ffffff', '#2f1524', '#4a1833', '#ffb3d6', '#e36aa7', { round: '0px 8px' }),
  TMBL: T('Tumbril', '#16120c', '#f4ecdd', '#b8a98d', '#a98f5e', '#51452e', '#4b3e25', '#d0b27a', '#17120a', '#2a2317', '#3d331f', '#fff0c9', '#c0a56f'),
  KRIG: T('Kruger', '#121315', '#f1f1f3', '#aeb1b8', '#a9adb5', '#474b53', '#3a3e46', '#c5272d', '#ffffff', '#24272c', '#33373f', '#e9edf5', '#d9595e'),
  ESPR: alien('Esperia'), XNAA: alien('Aopoa'), XIAN: alien('Aopoa'), GAMA: alien('Gatac'), BANU: alien('Banu'), VNCL: alien('Vanduul')
};
const blend = (a, b, k) => '#' + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * (1 - k) + parseInt(b.slice(i, i + 2), 16) * k).toString(16).padStart(2, '0')).join('');
// The game names a vehicle by class, such as DRAK_Cutlass_Black. The part before the first _ is the maker.
const makerOf = (cls) => MAKERS[(cls || '').split('_')[0].toUpperCase()];
const themeFor = (cls) => makerOf(cls) || NEUTRAL;
function paint(theme) {
  const look = document.documentElement.style;
  const all = { ...theme, 'jaw-color': theme.jaw, 'main-ink': theme.mainInk, track: blend(theme.bg, theme.line, .6), plate: blend(theme.bg, theme.line, .22), scope: blend(theme.line, theme.dim, .35) };
  for (const name of ['bg', 'ink', 'dim', 'frame', 'line', 'head', 'main', 'main-ink', 'btn', 'jaw-color', 'hot', 'mark', 'round', 'trim', 'track', 'plate', 'scope']) look.setProperty('--' + name, all[name]);
}
