from pjmespath._pjmespath import ParsedResult, compile, purge


class Parser:
    """JMESPath expression parser backed by the Rust engine."""

    def __init__(self, lookahead: int = 2) -> None:
        self._lookahead = lookahead

    def parse(self, expression: str | bytes | bytearray) -> ParsedResult:
        return compile(expression)

    @classmethod
    def purge(cls) -> None:
        purge()


__all__ = ["ParsedResult", "Parser"]
