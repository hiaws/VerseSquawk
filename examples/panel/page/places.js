'use strict';
// Where the places are, seen from above: million km from the star, and a 1 for a planet. A place with a name instead is
// at that planet, too close to it to be seen on its own. Rounded, and only for the picture.
const SYSTEMS = {
  Stanton: {
    "Hurston": [12.9, 0.0, 1], "Crusader": [-19.0, -2.7, 1], "ArcCorp": [18.6, -22.2, 1],
    "microTech": [22.5, 37.2, 1], "Lyria": "ArcCorp", "Wala": "ArcCorp", "Cellin": "Crusader", "Daymar": "Crusader",
    "Yela": "Crusader", "Aberdeen": "Hurston", "Arial": "Hurston", "Ita": "Hurston", "Magda": "Hurston",
    "Calliope": "microTech", "Clio": "microTech", "Euterpe": "microTech", "Area18": "ArcCorp", "Orison": "Crusader",
    "Lorville": "Hurston", "Grim HEX": "Crusader", "New Babbage": "microTech",
    "ARC-L1 Wide Forest Station": [16.7, -19.9], "ARC-L2 Lively Pathway Station": [20.5, -24.4],
    "ARC-L3 Modern Express Station": [-25.0, 14.5], "ARC-L4 Faint Glen Station": [28.5, 5.0],
    "ARC-L5 Yellow Core Station": [-9.9, -27.2], "Baijini Point": "ArcCorp",
    "CRU-L1 Ambitious Dream Station": [-17.1, -2.4], "CRU-L4 Shallow Fields Station": [-7.2, -17.8],
    "CRU-L5 Beautiful Glen Station": [-11.8, 15.1], "Security Post Kareah": "Crusader",
    "Seraphim Station": "Crusader", "Covalex Shipping Hub Gundo": "Crusader",
    "HUR-L1 Green Glade Station": [11.6, 0.0], "HUR-L2 Faithful Dream Station": [14.1, 0.0],
    "HUR-L3 Thundering Express Station": [-12.8, 0.0], "HUR-L4 Melodic Fields Station": [6.4, 11.1],
    "HUR-L5 High Course Station": [6.4, -11.1], "Everus Harbor": "Hurston",
    "MIC-L1 Shallow Frontier Station": [20.2, 33.5], "MIC-L2 Long Forest Station": [24.7, 40.9],
    "MIC-L3 Endless Odyssey Station": [-22.5, -37.2], "MIC-L4 Red Crossroads Station": [-21.0, 38.1],
    "MIC-L5 Modern Icarus Station": [43.4, -0.9], "Nyx Gateway": [-62.3, 23.5], "Terra Gateway": [51.1, -5.3],
    "Pyro Gateway": [3.3, -28.0], "Port Tressler": "microTech"
  },
  Pyro: {
    "Pyro I": [-7.9, -2.4, 1], "Monox": [6.1, -8.7, 1], "Bloom": [-16.1, 7.6, 1], "Pyro V": [-3.9, -42.8, 1],
    "Pyro IV": [-3.7, -43.1, 1], "Terminus": [-48.1, 48.5, 1], "Adir": "Pyro V", "Fairo": "Pyro V", "Fuego": "Pyro V",
    "Ignis": "Pyro V", "Vatra": "Pyro V", "Vuur": "Pyro V", "Orbituary": "Bloom", "Checkmate": [10.6, -1.0],
    "Starlight Service Station": [-14.6, 6.6], "Patch City": [14.5, -10.3], "Gaslight": [-4.3, -47.0],
    "Rod's Fuel 'N Supplies": [41.4, -11.3], "Rat's Nest": [-42.3, -7.3], "Endgame": [52.1, -44.1],
    "Dudley & Daughters": [-62.1, -28.6], "Megumi Refueling": [29.1, 61.8], "Nyx Gateway": [-35.3, -36.1],
    "Stanton Gateway": [34.2, 40.6], "Ruin Station": "Terminus"
  },
  Nyx: {
    "Nyx I": [6.5, -3.8, 1], "Levski": [-9.6, -11.5], "People's Service Station Alpha": [-45.8, -14.4],
    "People's Service Station Delta": [6.4, -3.8], "People's Service Station Lambda": [43.3, 20.7],
    "People's Service Station Theta": [40.5, -25.8], "QV Breaker Station BRK-127": [47.3, -8.3],
    "QV Breaker Station BRK-204": [-45.1, 16.4], "QV Breaker Station BRK-320": [-27.5, 39.3],
    "QV Breaker Station BRK-425": [27.5, -39.3], "QV Breaker Station BRK-546": [16.4, 45.1],
    "Pyro Gateway": [-12.0, 20.8], "Stanton Gateway": [-13.5, -23.4]
  }
};
