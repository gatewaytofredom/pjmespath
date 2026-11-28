from typing import Any

ASTNode = dict[str, Any]


def comparator(name: str, first: ASTNode, second: ASTNode) -> ASTNode:
    return {"type": "comparator", "children": [first, second], "value": name}


def current_node() -> ASTNode:
    return {"type": "current", "children": []}


def expref(expression: ASTNode) -> ASTNode:
    return {"type": "expref", "children": [expression]}


def function_expression(name: str, args: list[ASTNode]) -> ASTNode:
    return {"type": "function_expression", "children": args, "value": name}


def field(name: str) -> ASTNode:
    return {"type": "field", "children": [], "value": name}


def filter_projection(left: ASTNode, right: ASTNode, comparator_node: ASTNode) -> ASTNode:
    return {"type": "filter_projection", "children": [left, right, comparator_node]}


def flatten(node: ASTNode) -> ASTNode:
    return {"type": "flatten", "children": [node]}


def identity() -> ASTNode:
    return {"type": "identity", "children": []}


def index(idx: int) -> ASTNode:
    return {"type": "index", "value": idx, "children": []}


def index_expression(children: list[ASTNode]) -> ASTNode:
    return {"type": "index_expression", "children": children}


def key_val_pair(key_name: str, node: ASTNode) -> ASTNode:
    return {"type": "key_val_pair", "children": [node], "value": key_name}


def literal(literal_value: Any) -> ASTNode:
    return {"type": "literal", "value": literal_value, "children": []}


def multi_select_dict(nodes: list[ASTNode]) -> ASTNode:
    return {"type": "multi_select_dict", "children": nodes}


def multi_select_list(nodes: list[ASTNode]) -> ASTNode:
    return {"type": "multi_select_list", "children": nodes}


def or_expression(left: ASTNode, right: ASTNode) -> ASTNode:
    return {"type": "or_expression", "children": [left, right]}


def and_expression(left: ASTNode, right: ASTNode) -> ASTNode:
    return {"type": "and_expression", "children": [left, right]}


def not_expression(expr: ASTNode) -> ASTNode:
    return {"type": "not_expression", "children": [expr]}


def pipe(left: ASTNode, right: ASTNode) -> ASTNode:
    return {"type": "pipe", "children": [left, right]}


def projection(left: ASTNode, right: ASTNode) -> ASTNode:
    return {"type": "projection", "children": [left, right]}


def subexpression(children: list[ASTNode]) -> ASTNode:
    return {"type": "subexpression", "children": children}


def slice(start: int | None, end: int | None, step: int | None) -> ASTNode:
    return {"type": "slice", "children": [start, end, step]}


def value_projection(left: ASTNode, right: ASTNode) -> ASTNode:
    return {"type": "value_projection", "children": [left, right]}
