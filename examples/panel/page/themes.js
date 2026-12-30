'use strict';
// A theme is three colours: the ground, the text and the accent. panel.css mixes all others from them.
// To add your own, copy a line. `ships` are the first words of the ship names that it goes with.
// The colours are guesses from the makers' ships, not official ones. `light` is for a light ground.
const THEMES = [
  { name: 'Neutral', bg: '#131416', ink: '#eceded', accent: '#c9ced4' },
  { name: 'Daylight', bg: '#f1f3f5', ink: '#14181d', accent: '#1d5fbf', light: true },
  { name: 'Night red', bg: '#0e0605', ink: '#ff9f8f', accent: '#e8452f' },
  { name: 'Contrast', bg: '#000000', ink: '#ffffff', accent: '#ffe600' },
  { name: 'Drake', bg: '#15100a', ink: '#f7ebdc', accent: '#ee7d1a', ships: ['Drake'] },
  { name: 'Origin', bg: '#e9eef3', ink: '#10202e', accent: '#2c7fb8', light: true, ships: ['Origin'] },
  { name: 'RSI', bg: '#0a1020', ink: '#e6efff', accent: '#4f8bf0', ships: ['RSI', 'Roberts'] },
  { name: 'Aegis', bg: '#0a1416', ink: '#dff0ef', accent: '#4fb0b8', ships: ['Aegis'] },
  { name: 'Anvil', bg: '#11130c', ink: '#eef0e0', accent: '#a3ad6b', ships: ['Anvil'] },
  { name: 'Crusader', bg: '#0f1822', ink: '#eef7ff', accent: '#9bd3f5', ships: ['Crusader'] },
  { name: 'MISC', bg: '#0d1413', ink: '#e8f3f1', accent: '#1bb5a6', ships: ['MISC'] },
  { name: 'Argo', bg: '#141308', ink: '#f6f3df', accent: '#f5cf12', ships: ['Argo', 'ARGO'] },
  { name: 'Mirai', bg: '#180b14', ink: '#ffe9f5', accent: '#e04a96', ships: ['Mirai'] },
  { name: 'Tumbril', bg: '#16120c', ink: '#f4ecdd', accent: '#d0b27a', ships: ['Tumbril'] },
  { name: 'Kruger', bg: '#121315', ink: '#f1f1f3', accent: '#dd4a51', ships: ['Kruger'] },
  { name: 'Alien', bg: '#120c1c', ink: '#f0e8ff', accent: '#a06cf0', ships: ['Esperia', 'Aopoa', 'Gatac', 'Banu', 'Vanduul'] }
];
const themeOfShip = (ship) => THEMES.find((theme) => theme.ships?.some((word) => (ship ?? '').startsWith(word + ' '))) ?? THEMES[0];
function paint(theme) {
  const root = document.documentElement;
  for (const name of ['bg', 'ink', 'accent']) root.style.setProperty('--' + name, theme[name]);
  root.classList.toggle('light', !!theme.light);
}
