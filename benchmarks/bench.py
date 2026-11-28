import time

import pjmespath

try:
    import jmespath
except ImportError:
    jmespath = None  # type: ignore[assignment]


SMALL_DATA = {"foo": {"bar": {"baz": "value"}}}
SMALL_EXPR = "foo.bar.baz"

MEDIUM_DATA = {
    "Reservations": [
        {
            "ReservationId": f"r-{i}",
            "Instances": [
                {
                    "InstanceId": f"i-{i}-{j}",
                    "InstanceType": "t3.micro" if j % 2 == 0 else "m5.large",
                    "State": {"Name": "running" if (i + j) % 3 != 0 else "stopped"},
                    "Tags": [{"Key": "Name", "Value": f"node-{i}-{j}"}],
                }
                for j in range(10)
            ],
        }
        for i in range(20)
    ]
}
MEDIUM_EXPR = "Reservations[].Instances[?State.Name=='running'].{id: InstanceId, type: InstanceType}[]"

LARGE_DATA = {
    "items": [
        {
            "id": i,
            "name": f"service_identifier_{i}_prod_us_east_1",
            "score": (i * 17) % 100,
            "active": i % 2 == 0,
            "meta": {"region": "us-east-1" if i % 2 == 0 else "eu-west-1", "tier": i % 5},
        }
        for i in range(1000)
    ]
}
LARGE_EXPR = "sort_by(items[?active && score >= `50`], &score)[*].{id: id, name: name, region: meta.region}"


def bench(fn, iters: int) -> float:
    for _ in range(min(50, iters // 10)):
        fn()
    t0 = time.perf_counter()
    for _ in range(iters):
        fn()
    t1 = time.perf_counter()
    return ((t1 - t0) / iters) * 1e6


def main() -> None:
    print(f"{'Workload':<24} {'jmespath (us)':>14} {'pjmespath (us)':>15} {'Speedup':>10}")
    print("-" * 67)
    cases = [
        ("Small (search)", SMALL_EXPR, SMALL_DATA, 10_000, False),
        ("Small (compiled)", SMALL_EXPR, SMALL_DATA, 20_000, True),
        ("Medium AWS (search)", MEDIUM_EXPR, MEDIUM_DATA, 1_000, False),
        ("Medium AWS (compiled)", MEDIUM_EXPR, MEDIUM_DATA, 2_000, True),
        ("Large 1k (search)", LARGE_EXPR, LARGE_DATA, 300, False),
        ("Large 1k (compiled)", LARGE_EXPR, LARGE_DATA, 500, True),
    ]
    for label, expr, data, iters, compiled in cases:
        if compiled:
            our_c = pjmespath.compile(expr)
            our_us = bench(lambda: our_c.search(data), iters)
            if jmespath is not None:
                ref_c = jmespath.compile(expr)
                ref_us = bench(lambda: ref_c.search(data), iters)
            else:
                ref_us = 0.0
        else:
            our_us = bench(lambda: pjmespath.search(expr, data), iters)
            if jmespath is not None:
                ref_us = bench(lambda: jmespath.search(expr, data), iters)
            else:
                ref_us = 0.0
        if jmespath is not None and our_us > 0:
            print(f"{label:<24} {ref_us:>14.2f} {our_us:>15.2f} {ref_us / our_us:>9.2f}x")
        else:
            print(f"{label:<24} {'N/A':>14} {our_us:>15.2f} {'N/A':>10}")


if __name__ == "__main__":
    main()
