"""Compare local and byte-range raster reads through the installed package."""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
RASTER = ROOT / "tests/fixtures/corpus/red.tif"
PREVIEW = "/singleband/lagoon/{}/preview.png?stretch_range=%5B0%2C3000%5D"
HTTP_PATH = "/red.tif"
BUCKET_PATH = "/bucket/red.tif"
BUCKET_LOCATION = "gs://bucket/red.tif"


def require(condition, message):
    if not condition:
        raise AssertionError(message)


def preview(rcfp, database, name):
    status, kind, body, _ = rcfp.request(database, "GET", PREVIEW.format(name))
    require(status == 200 and kind == "image/png", f"{name} request failed")
    with Image.open(io.BytesIO(body)) as image:
        return np.asarray(image.convert("RGBA")).copy()


def cloud_storage_child(out, name):
    import rcfp

    database = out / f"{name}.sqlite"
    store = rcfp.DataStore(database)
    store.create(["location", "source"])
    store.insert(["lagoon", name], BUCKET_LOCATION)
    np.save(out / f"{name}.npy", preview(rcfp, database, name))


def cloud_storage(out, name, options):
    # TC_GDAL_OPTIONS disables the native TIFF reader for the whole process.
    environment = dict(os.environ, TC_GDAL_OPTIONS=json.dumps(options))
    subprocess.run(
        [sys.executable, __file__, "--out", str(out), "--cloud-storage-child", name],
        env=environment,
        check=True,
    )
    return np.load(out / f"{name}.npy")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cloud-storage-child", help=argparse.SUPPRESS)
    args = parser.parse_args()
    out = args.out.resolve()
    if args.cloud_storage_child:
        cloud_storage_child(out, args.cloud_storage_child)
        return
    out.mkdir(parents=True, exist_ok=False)
    import rcfp

    fixture = next(
        row
        for row in json.loads(
            (ROOT / "tests/fixtures/corpus/manifest.json").read_text()
        )["fixtures"]
        if row["id"] == "red"
    )
    require(
        hashlib.sha256(RASTER.read_bytes()).hexdigest() == fixture["sha256"],
        "raster fixture changed",
    )
    requests = []
    payload = RASTER.read_bytes()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, _format, *_args):
            pass

        def respond(self, send_body):
            if self.path not in (HTTP_PATH, BUCKET_PATH):
                self.send_error(404)
                return
            header = self.headers.get("Range")
            if header and header.startswith("bytes="):
                bounds = header[6:].split("-", 1)
                start = int(bounds[0])
                stop = int(bounds[1]) if bounds[1] else len(payload) - 1
                stop = min(stop, len(payload) - 1)
                data = payload[start : stop + 1]
                self.send_response(206)
                self.send_header(
                    "Content-Range", f"bytes {start}-{stop}/{len(payload)}"
                )
            else:
                data = payload
                self.send_response(200)
            self.send_header("Content-Type", "image/tiff")
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Accept-Ranges", "bytes")
            self.end_headers()
            authorization = self.headers.get("Authorization")
            requests.append(
                {
                    "method": self.command,
                    "path": self.path,
                    "range": header,
                    "authorization": authorization.split(" ")[0]
                    if authorization
                    else None,
                    "bytes": len(data),
                }
            )
            if send_body:
                self.wfile.write(data)

        def do_HEAD(self):
            self.respond(False)

        def do_GET(self):
            self.respond(True)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        database = out / "catalog.sqlite"
        store = rcfp.DataStore(database)
        store.create(["location", "source"])
        store.insert(["lagoon", "local"], RASTER)
        endpoint = f"http://127.0.0.1:{server.server_port}"
        store.insert(["lagoon", "remote"], endpoint + HTTP_PATH)
        images = {name: preview(rcfp, database, name) for name in ("local", "remote")}
        require(
            np.array_equal(images["local"], images["remote"]),
            "local and remote decoded images differ",
        )
        require(
            any(
                request["range"] is not None
                for request in requests
                if request["path"] == HTTP_PATH
            ),
            "remote reader sent no byte ranges",
        )

        # The loopback server stands in for the Cloud Storage endpoint.
        bucket = {"CPL_GS_ENDPOINT": endpoint + "/"}
        for name, options, authorization in (
            ("gs", {"GS_NO_SIGN_REQUEST": "YES"}, None),
            (
                "gs-hmac",
                {
                    "GS_ACCESS_KEY_ID": "contract-access-id",
                    "GS_SECRET_ACCESS_KEY": "contract-secret",
                    # An inherited GS_NO_SIGN_REQUEST=YES would send unsigned requests.
                    "GS_NO_SIGN_REQUEST": "NO",
                },
                "GOOG1",
            ),
        ):
            start = len(requests)
            images[name] = cloud_storage(out, name, {**bucket, **options})
            require(
                np.array_equal(images["local"], images[name]),
                f"local and {name} decoded images differ",
            )
            reads = [
                request
                for request in requests[start:]
                if request["path"] == BUCKET_PATH and request["method"] == "GET"
            ]
            require(
                reads and all(request["range"] is not None for request in reads),
                f"{name} reads were not limited to byte ranges",
            )
            require(
                all(request["authorization"] == authorization for request in reads),
                f"{name} requests carried unexpected authorization",
            )
        report = {
            "package_version": rcfp.__version__,
            "requests": requests,
            "ranged_requests": sum(
                request["range"] is not None for request in requests
            ),
            "decoded_image_sha256": hashlib.sha256(
                images["remote"].tobytes()
            ).hexdigest(),
        }
        (out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
        print(
            json.dumps(
                {
                    "requests": len(requests),
                    "ranged_requests": report["ranged_requests"],
                }
            )
        )
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=5)


if __name__ == "__main__":
    main()
