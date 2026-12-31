"""Plays the game for the window tests, with made-up values:  python game.py FOLDER PORT SECONDS SCENE

SCENE is a file in FOLDER, read again for every frame, so a test can change it at any time. It is one line:

    class|ship|shard|place|name of the player|whether the air can be breathed: yes, no, or - for not known

Without a class or with "foot", the player is on foot. A "-" as the name is a player without one, as in the game's menu.
The word "silent" alone: the game runs but sends nothing. Each action that is pressed goes into pressed-PORT.txt, and
answer-PORT.txt has the answer: a number, "denied" or "silent".
"""

import json
import math
import struct
import sys
import time
from concurrent import futures
from pathlib import Path

import grpc

FIELDS = json.loads((Path(__file__).parents[2] / "src/fields.json").read_text(encoding="utf-8"))
MESSAGES, STATES = FIELDS["messages"], FIELDS["states"]
WORD = ("authorization", "Bearer made-up")


def number(n):
    out = b""
    while n > 127:
        out, n = out + bytes([n & 127 | 128]), n >> 7
    return out + bytes([n])


def field(at, kind, value):
    """One field as the game sends it. `kind` is as in src/fields.json."""
    kind = kind.lstrip("?")
    if kind.startswith("+"):
        return b"".join(field(at, kind[1:], one) for one in value)
    if kind == "float":
        return number(at << 3 | 5) + struct.pack("<f", value)
    if kind == "double":
        return number(at << 3 | 1) + struct.pack("<d", value)
    if kind in STATES:
        return number(at << 3) + number(next(int(n) for n, name in STATES[kind].items() if name == value))
    if kind in MESSAGES or kind == "string":
        body = message(kind, value) if kind in MESSAGES else value.encode()
        return number(at << 3 | 2) + number(len(body)) + body
    return number(at << 3) + number(int(value))


def message(name, values):
    at = {field_name: (int(n), kind) for n, (field_name, kind) in MESSAGES[name].items()}
    return b"".join(field(*at[key], value) for key, value in values.items())


def gauge(now, most=100.0):
    return {"current": now, "max": most}


def ship(class_name, name, sway):
    lights = dict.fromkeys(("pwr", "wpn", "thr", "cool", "qdrv", "radr", "prox", "hit", "misl"), "nominal")
    return {
        "state": {
            "name": name,
            "class_name": class_name,
            "manufacturer": "Made-up Works",
            "type": "spaceship",
            "lights_enabled": True,
            "doors": {"open_state": "closed", "lock_state": "locked"},
            "annunciators": {**lights, "shld": "major on"},
            "flight": {
                "state": {"is_landed": False, "gear": "retracted"},
                "settings": {"ifcs_coupled": {"enabled": True, "active": True}, "ifcs_g_safe": {"enabled": True, "active": True}},
                "instruments": {
                    "speed": 212.4 + sway,
                    "hydrogen_fuel": 0.7,
                    "quantum_fuel": 0.2,
                    "g_meter": gauge(1.0, 8.0),
                    "boost": {"reserves": 0.8},
                    "altitude": 1240.2,
                    "radar_altitude": 1240.2,
                    "heading": 90.0,
                },
            },
            "power": dict.fromkeys(("powerplants", "engines", "weapons", "coolers", "life_support", "sensors", "shield_generators"), True),
            "shields": {"level": 0.84, "faces": [0.7, 0.9, 0.9, 0.85]},
            "health": 0.94,
            "master_mode": {"mode": "scm", "spooled": True},
            "quantum_travel": {"state": "idle"},
        }
    }


def frame(scene):
    # Never quite still, as in the real game: some of what Verseband sends goes out when a value changes.
    sway = math.sin(time.time())
    class_name, name, shard, place, player, air = (scene.split("|") + [""] * 6)[:6]
    aboard = class_name not in ("", "foot")
    location = [{"id": f"made_up_{n}", "display_name": part} for n, part in enumerate(place.split(" > ") if place else ["Stanton System", "Stanton"])]
    environment = {"external_temperature": 21.0, "breathable_atmosphere": air != "no"}
    if air == "-":
        del environment["breathable_atmosphere"]
    values = {
        "header": {},
        "actor": {
            "vitals": {
                **{key: gauge(100.0) for key in ("health", "oxygen", "hunger", "thirst")},
                "body_temperature": gauge(36.6),
                "heart_rate": 72.0 + 3 * sway,
                "gravity": 1.0,
                "pressure": 1.0,
            },
            "state": {
                "locomotion": "seated" if aboard else "on foot",
                "uec_balance": 12345,
                "location": {"hierarchy": location, "jurisdiction": {"id": "made_up", "display_name": "UEE"}},
                "player_name": {"": "Test_Pilot", "-": ""}.get(player, player),
                **({"crew_role": "pilot", "seat_name": "Pilot Seat", "operator_mode": "flight"} if aboard else {}),
            },
            "environment": environment,
        },
        "game": {"state": "in game", "game_mode": "SC_Default", "debug": {"fps": 60.0, "shard_id": shard}},
    }
    if aboard:
        values["vehicle"] = ship(class_name, name, sway)
        values["weapons"] = {}
    return message("TelemetryStreamResponse", values)


class Game(grpc.GenericRpcHandler):
    def __init__(self, folder, port, scene):
        self.folder, self.port, self.scene = folder, port, scene

    def service(self, call):
        kind = call.method.rsplit("/", 1)[-1]
        if kind == "TelemetryStream":
            return grpc.unary_stream_rpc_method_handler(self.stream)
        if kind == "TriggerGameAction":
            return grpc.unary_unary_rpc_method_handler(self.press)

    def stream(self, _, context):
        if WORD not in context.invocation_metadata():
            context.abort(grpc.StatusCode.UNAUTHENTICATED, "wrong passphrase")
        while context.is_active():
            scene = (self.folder / self.scene).read_text(encoding="utf-8").strip()
            if scene and scene != "silent":
                yield frame(scene)
            time.sleep(0.05)

    def press(self, request, context):
        good, answer = WORD in context.invocation_metadata(), self.folder / f"answer-{self.port}.txt"
        says = answer.read_text().strip() if answer.exists() else "1"
        # The request is the name of the action, as field 1.
        action = request[2 : 2 + request[1]].decode()
        with open(self.folder / f"pressed-{self.port}.txt", "a", encoding="utf-8") as log:
            log.write(f"{time.time():.2f} {action} {good} {says}\n")
        if not good:
            context.abort(grpc.StatusCode.UNAUTHENTICATED, "wrong passphrase")
        if says == "denied":
            context.abort(grpc.StatusCode.PERMISSION_DENIED, "off")
        if says == "silent":
            time.sleep(5)
        return field(1, "int32", int(says) if says.isdigit() else 1)


if __name__ == "__main__":
    folder, port, seconds, scene = Path(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
    server = grpc.server(futures.ThreadPoolExecutor(8), options=[("grpc.so_reuseport", 0)])
    server.add_generic_rpc_handlers([Game(folder, port, scene)])
    if not server.add_insecure_port(f"127.0.0.1:{port}"):
        sys.exit("The port is in use.")
    server.start()
    print("up", flush=True)
    time.sleep(seconds)
