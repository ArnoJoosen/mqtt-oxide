# /// script
# requires-python = ">=3.9"
# dependencies = ["paho-mqtt>=2.0", "amqtt>=0.11"]
# ///
"""Publish test data to a broker so MQTT Oxide can be tried out.

Run it with uvx (no install needed). To start a throwaway local broker *and* publish to
it, then add a `localhost:1883` connection in MQTT Oxide:

    uvx --with paho-mqtt --with amqtt python scripts/publish_test.py --serve

To publish to a broker that is already running:

    uvx --with paho-mqtt python scripts/publish_test.py --host 192.168.1.10

or use `uv run scripts/publish_test.py ...`, which installs both packages from the header.

It publishes, under the `--prefix` topic (default `oxide-test`):

  int, float, text, bool   scalar payloads that change every second
  sensor                   a JSON object
  nested                   nested JSON with arrays
  burst                    irregular bursts and gaps, to exercise the arrival timeline
  binary                   non-text bytes (hex view)
  empty                    an empty payload
  retained/note            a retained message, sent once
  big                      a payload larger than the 64 KiB preview limit
  deep/a/b/c/d/e/f/g/h/i/j a deeply nested topic (indent test)
  many/<n>                 many topics (--topics), for tree and memory limits
"""

import argparse
import asyncio
import json
import math
import random
import ssl
import sys
import threading
import time

import paho.mqtt.client as mqtt


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--host", default="localhost")
    parser.add_argument("--port", type=int, default=1883)
    parser.add_argument("--username")
    parser.add_argument("--password")
    parser.add_argument("--tls", action="store_true", help="connect with TLS")
    parser.add_argument("--prefix", default="oxide-test", help="root topic")
    parser.add_argument("--duration", type=float, default=60.0,
                        help="seconds to keep publishing (0 = until Ctrl+C)")
    parser.add_argument("--topics", type=int, default=50,
                        help="number of extra topics under <prefix>/many")
    parser.add_argument("--qos", type=int, choices=(0, 1), default=0)
    parser.add_argument("--serve", action="store_true",
                        help="start a local broker (amqtt) and publish to it")
    parser.add_argument("--broker-only", action="store_true",
                        help="start the local broker and publish nothing; stop with Ctrl+C")
    parser.add_argument("--bind", default="127.0.0.1",
                        help="address the local broker listens on (0.0.0.0 = all interfaces)")
    return parser.parse_args()


class LocalBroker:
    """A small in-process MQTT broker for testing (anonymous access, no persistence)."""

    def __init__(self, bind: str, port: int) -> None:
        self.bind, self.port = bind, port
        self.loop = asyncio.new_event_loop()
        self.broker = None
        self.started = threading.Event()
        self.error = None
        self.thread = threading.Thread(target=self._run, daemon=True)

    def _run(self) -> None:
        asyncio.set_event_loop(self.loop)
        try:
            self.loop.run_until_complete(self._serve())
        except Exception as error:  # reported to the main thread
            self.error = error
            self.started.set()

    async def _serve(self) -> None:
        from amqtt.broker import Broker

        self.broker = Broker({
            "listeners": {"default": {"type": "tcp", "bind": f"{self.bind}:{self.port}"}},
            "sys_interval": 10,
            "auth": {"allow-anonymous": True},
            "plugins": {
                "amqtt.plugins.authentication.AnonymousAuthPlugin": {"allow_anonymous": True},
                "amqtt.plugins.sys.broker.BrokerSysPlugin": {"sys_interval": 10},
            },
        })
        await self.broker.start()
        self.started.set()
        await asyncio.Event().wait()

    def start(self) -> None:
        self.thread.start()
        if not self.started.wait(timeout=20) or self.error:
            sys.exit(f"Could not start the local broker: {self.error or 'timed out'}")

    def stop(self) -> None:
        if self.broker is not None:
            try:
                asyncio.run_coroutine_threadsafe(self.broker.shutdown(), self.loop).result(5)
            except Exception:
                pass


def connect(args: argparse.Namespace) -> mqtt.Client:
    client = mqtt.Client(mqtt.CallbackAPIVersion.VERSION2, client_id=f"oxide-test-{random.randrange(1 << 32):08x}")
    if args.username:
        client.username_pw_set(args.username, args.password)
    if args.tls:
        client.tls_set(cert_reqs=ssl.CERT_REQUIRED)
    try:
        client.connect(args.host, args.port, keepalive=30)
    except OSError as error:
        sys.exit(f"Could not connect to {args.host}:{args.port}: {error}")
    client.loop_start()
    return client


def main() -> None:
    args = parse_args()
    broker = None
    if args.serve or args.broker_only:
        broker = LocalBroker(args.bind, args.port)
        broker.start()
        shown = "localhost" if args.bind in ("127.0.0.1", "0.0.0.0") else args.bind
        print(f"Local broker running on {args.bind}:{args.port} - add a connection to {shown}:{args.port}", flush=True)
        if args.broker_only:
            try:
                while True:
                    time.sleep(1)
            except KeyboardInterrupt:
                broker.stop()
                return
        args.host = "127.0.0.1" if args.bind == "0.0.0.0" else args.bind
    client = connect(args)
    prefix = args.prefix.strip("/")

    def publish(topic: str, payload, retain: bool = False) -> None:
        client.publish(f"{prefix}/{topic}", payload, qos=args.qos, retain=retain)

    # Sent once at the start.
    publish("retained/note", "Hello from publish_test.py", retain=True)
    publish("big", "x" * 100_000)
    publish("empty", b"")
    publish("binary", bytes(range(0, 256, 7)))
    publish("deep/a/b/c/d/e/f/g/h/i/j", "deep topic")
    for number in range(args.topics):
        publish(f"many/group-{number % 5}/topic-{number}", str(number), retain=number % 7 == 0)
    print(f"Publishing to {args.host}:{args.port} under '{prefix}/' - Ctrl+C to stop", flush=True)

    started = time.monotonic()
    tick = 0
    next_burst = 0.0
    try:
        while args.duration == 0 or time.monotonic() - started < args.duration:
            now = time.monotonic() - started
            publish("int", str(tick))
            publish("float", f"{20 + 5 * math.sin(tick / 5):.2f}")
            publish("text", f"Hello number {tick}")
            publish("bool", "true" if tick % 2 == 0 else "false")
            publish("sensor", json.dumps({
                "device": "living-room",
                "temperature": round(20 + 5 * math.sin(tick / 5), 1),
                "humidity": 40 + tick % 10,
                "online": True,
            }))
            if tick % 5 == 0:
                publish("nested", json.dumps({
                    "id": tick,
                    "tags": ["a", "b", {"deep": [1, 2, 3]}],
                    "position": {"x": random.random(), "y": random.random(), "name": None},
                }))
            # Irregular bursts and quiet gaps make the arrival timeline interesting.
            if now >= next_burst:
                for _ in range(random.choice([1, 1, 2, 3, 6, 10])):
                    publish("burst", str(random.randint(0, 1000)))
                    time.sleep(random.uniform(0.02, 0.15))
                next_burst = now + random.choice([0.5, 1, 2, 4, 8])
            tick += 1
            time.sleep(1.0)
    except KeyboardInterrupt:
        pass
    finally:
        client.loop_stop()
        client.disconnect()
    print(f"Done after {tick} rounds.", flush=True)
    if broker is not None:
        # Keep the broker up after publishing so the data can still be browsed.
        print("Broker still running - press Ctrl+C to stop it.", flush=True)
        try:
            while True:
                time.sleep(1)
        except KeyboardInterrupt:
            broker.stop()


if __name__ == "__main__":
    main()
