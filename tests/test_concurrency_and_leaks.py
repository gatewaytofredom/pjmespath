import threading
import tracemalloc

import pjmespath


def test_eight_thread_concurrency_hammer() -> None:
    data = {
        "Reservations": [
            {"Instances": [{"InstanceId": f"i-{i}", "State": {"Name": "running" if i % 2 == 0 else "stopped"}}]}
            for i in range(50)
        ]
    }
    expr = "Reservations[].Instances[?State.Name=='running'].InstanceId[]"
    errors: list[BaseException] = []

    def worker(tid: int) -> None:
        try:
            for i in range(500):
                res = pjmespath.search(expr, data)
                assert len(res) == 25
                if i % 50 == 0:
                    compiled = pjmespath.compile(f"Reservations[{tid % 10}].Instances[0].InstanceId")
                    assert compiled.search(data) == f"i-{tid % 10}"
        except BaseException as exc:
            errors.append(exc)

    threads = [threading.Thread(target=worker, args=(t,)) for t in range(8)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    assert not errors


def test_tracemalloc_no_memory_leak() -> None:
    data = {"items": [{"name": "a", "val": 1}, {"name": "b", "val": 2}]}
    compiled = pjmespath.compile("items[?val > `1`].name")

    # Warm up
    for _ in range(500):
        compiled.search(data)
        pjmespath.search("items[*].val", data)

    tracemalloc.start()
    snap1 = tracemalloc.take_snapshot()
    for _ in range(20_000):
        res = compiled.search(data)
        assert res == ["b"]
    snap2 = tracemalloc.take_snapshot()
    tracemalloc.stop()

    diff = snap2.compare_to(snap1, "lineno")
    total_growth = sum(stat.size_diff for stat in diff if stat.size_diff > 0)
    # 20k iterations should not leak; allow small Python runtime variance (< 256 KiB)
    assert total_growth < 256 * 1024, f"Unexpected memory growth: {total_growth} bytes"
