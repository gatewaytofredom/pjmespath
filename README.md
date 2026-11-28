# pjmespath

[![CI](https://github.com/gatewaytofredom/pjmespath/actions/workflows/ci.yml/badge.svg)](https://github.com/gatewaytofredom/pjmespath/actions/workflows/ci.yml)
[![PyPI](https://img.shields.io/pypi/v/pjmespath.svg)](https://pypi.org/project/pjmespath/)
[![Python Versions](https://img.shields.io/pypi/pyversions/pjmespath.svg)](https://pypi.org/project/pjmespath/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/gatewaytofredom/pjmespath/blob/main/LICENSE)

Fast JMESPath JSON query engine for Python — a drop-in replacement for `jmespath` that runs **7–10× faster**.

## Install

```bash
pip install pjmespath
```

Prebuilt wheels are included for Linux, macOS, and Windows (Python 3.9+, no Rust toolchain needed).

## Usage

```python
import pjmespath

data = {"people": [{"name": "Alice", "age": 30}, {"name": "Bob", "age": 25}]}
names = pjmespath.search("people[?age > `26`].name", data)
# ['Alice']
```

## Performance

| Workload | `jmespath` | `pjmespath` (x86-64) | `pjmespath` (Apple M4) |
|---|---:|---:|---:|
| Small (`search`) | 2.38 µs | 0.23 µs (10.25×) | 0.19 µs (7.16×) |
| Medium AWS (`search`) | 473.23 µs | 59.31 µs (7.98×) | 41.20 µs (7.96×) |
| Large 1k (`search`) | 1747.77 µs | 203.99 µs (8.57×) | 144.29 µs (8.16×) |

## Under the hood

- Written in Rust (PyO3) with zero external runtime dependencies and runtime SIMD dispatch (AVX2 / SSE2 / ARM64 NEON)
- Compact `cp39-abi3` wheel with PEP 561 type stubs (`py.typed` + `__init__.pyi`)

## License

MIT
