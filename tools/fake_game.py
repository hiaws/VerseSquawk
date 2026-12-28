"""Plays a recording as if it were the game, for tests without Star Citizen.

    python tools\\fake_game.py --passphrase test --recording RECORDING.jsonl

It speaks the same gRPC service as the game, on this computer only.
"""

import argparse
import json
import sys
import time
from concurrent import futures
from pathlib import Path

import grpc
from google.protobuf.json_format import ParseDict

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "logger" / "generated"))
from sc.game.telemetry.v1 import api_pb2, api_pb2_grpc  # noqa: E402


# The game sends the largest float for "no ground below". Rounded in JSON, it is too large to read back.
FLOAT_MAX = 3.4028234663852886e38


def number(text):
    return max(-FLOAT_MAX, min(FLOAT_MAX, float(text)))


class FakeGame(api_pb2_grpc.GameTelemetryServiceServicer):
    def __init__(self, frames, passphrase, silent_after):
        self.frames, self.passphrase = frames, passphrase
        self.start = time.monotonic()
        self.silent_at = self.start + silent_after

    def TelemetryStream(self, request, context):
        if ("authorization", f"Bearer {self.passphrase}") not in context.invocation_metadata():
            context.abort(grpc.StatusCode.UNAUTHENTICATED, "wrong passphrase")
        # Every client sees the same moment of the recording, however often it connects.
        while context.is_active():
            now = time.monotonic()
            if now < self.silent_at:
                yield self.frames[int((now - self.start) / 0.05) % len(self.frames)]
            time.sleep(0.05)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--recording", type=Path, required=True, help="telemetry of your own, one frame in JSON on each line")
    ap.add_argument("--port", type=int, default=2950)
    ap.add_argument("--passphrase", required=True, help="made up, not the one of the real game")
    ap.add_argument("--speed", type=int, default=1, help="skip frames to play this many times faster")
    ap.add_argument("--silent-after", type=float, default=float("inf"), help="hang after this many seconds")
    args = ap.parse_args()
    with args.recording.open(encoding="utf-8") as lines:
        frames = [ParseDict(json.loads(line, parse_float=number), api_pb2.TelemetryStreamResponse(), ignore_unknown_fields=True)
                  for line in list(lines)[::args.speed]]
    server = grpc.server(futures.ThreadPoolExecutor(8), options=[("grpc.so_reuseport", 0)])
    api_pb2_grpc.add_GameTelemetryServiceServicer_to_server(FakeGame(frames, args.passphrase, args.silent_after), server)
    if not server.add_insecure_port(f"127.0.0.1:{args.port}"):
        sys.exit("The port is in use.")
    server.start()
    print(f"Fake game on 127.0.0.1:{args.port}, {len(frames)} frames", flush=True)
    server.wait_for_termination()


if __name__ == "__main__":
    main()
