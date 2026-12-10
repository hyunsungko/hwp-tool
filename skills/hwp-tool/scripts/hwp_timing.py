import contextlib
import os
import sys
import time

T0 = time.perf_counter()


def on():
    return os.environ.get("HWP_TIMING") == "1"


@contextlib.contextmanager
def stage(name):
    t = time.perf_counter()
    try:
        yield
    finally:
        if on():
            print(f"[시간] {name}: {time.perf_counter() - t:.2f}초", file=sys.stderr, flush=True)


def total(name="전체"):
    if on():
        print(f"[시간] {name}: {time.perf_counter() - T0:.2f}초", file=sys.stderr, flush=True)
