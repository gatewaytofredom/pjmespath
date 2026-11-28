use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};

#[derive(Debug, Clone, PartialEq)]
pub enum LiteralValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Array(Vec<LiteralValue>),
    Object(Vec<(String, LiteralValue)>),
}

impl LiteralValue {
    pub fn to_py<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match self {
            LiteralValue::Null => Ok(py.None().into_bound(py)),
            LiteralValue::Bool(b) => Ok((*b).into_pyobject(py)?.to_owned().into_any()),
            LiteralValue::Int(i) => Ok((*i).into_pyobject(py)?.into_any()),
            LiteralValue::Float(f) => Ok((*f).into_pyobject(py)?.into_any()),
            LiteralValue::String(s) => Ok(s.into_pyobject(py)?.into_any()),
            LiteralValue::Array(items) => {
                let list = PyList::empty(py);
                for item in items {
                    list.append(item.to_py(py)?)?;
                }
                Ok(list.into_any())
            }
            LiteralValue::Object(pairs) => {
                let dict = PyDict::new(py);
                for (k, v) in pairs {
                    dict.set_item(k, v.to_py(py)?)?;
                }
                Ok(dict.into_any())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompOp {
    Eq,
    Ne,
    Lt,
    Lte,
    Gt,
    Gte,
}

impl CompOp {
    pub fn as_str(self) -> &'static str {
        match self {
            CompOp::Eq => "eq",
            CompOp::Ne => "ne",
            CompOp::Lt => "lt",
            CompOp::Lte => "lte",
            CompOp::Gt => "gt",
            CompOp::Gte => "gte",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Field(String),
    Subexpression(Vec<Expr>),
    Index(isize),
    Slice {
        start: Option<isize>,
        stop: Option<isize>,
        step: Option<isize>,
    },
    IndexExpression(Vec<Expr>),
    Projection {
        left: Box<Expr>,
        right: Box<Expr>,
    },
    ValueProjection {
        left: Box<Expr>,
        right: Box<Expr>,
    },
    FilterProjection {
        left: Box<Expr>,
        right: Box<Expr>,
        condition: Box<Expr>,
    },
    Flatten(Box<Expr>),
    Identity,
    Current,
    Literal(LiteralValue),
    MultiSelectList(Vec<Expr>),
    MultiSelectDict(Vec<(String, Expr)>),
    Or(Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Pipe(Box<Expr>, Box<Expr>),
    Comparator {
        op: CompOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Function {
        name: String,
        args: Vec<Expr>,
    },
    Expref(Box<Expr>),
}

impl Expr {
    pub fn to_py_ast<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        match self {
            Expr::Field(name) => {
                d.set_item("type", "field")?;
                d.set_item("children", PyList::empty(py))?;
                d.set_item("value", name)?;
            }
            Expr::Subexpression(children) => {
                d.set_item("type", "subexpression")?;
                d.set_item("children", children_to_py(py, children)?)?;
            }
            Expr::Index(idx) => {
                d.set_item("type", "index")?;
                d.set_item("value", *idx)?;
                d.set_item("children", PyList::empty(py))?;
            }
            Expr::Slice { start, stop, step } => {
                d.set_item("type", "slice")?;
                let list = PyList::empty(py);
                list.append(*start)?;
                list.append(*stop)?;
                list.append(*step)?;
                d.set_item("children", list)?;
            }
            Expr::IndexExpression(children) => {
                d.set_item("type", "index_expression")?;
                d.set_item("children", children_to_py(py, children)?)?;
            }
            Expr::Projection { left, right } => {
                d.set_item("type", "projection")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
            }
            Expr::ValueProjection { left, right } => {
                d.set_item("type", "value_projection")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
            }
            Expr::FilterProjection {
                left,
                right,
                condition,
            } => {
                d.set_item("type", "filter_projection")?;
                let list = PyList::empty(py);
                list.append(left.to_py_ast(py)?)?;
                list.append(right.to_py_ast(py)?)?;
                list.append(condition.to_py_ast(py)?)?;
                d.set_item("children", list)?;
            }
            Expr::Flatten(inner) => {
                d.set_item("type", "flatten")?;
                let list = PyList::empty(py);
                list.append(inner.to_py_ast(py)?)?;
                d.set_item("children", list)?;
            }
            Expr::Identity => {
                d.set_item("type", "identity")?;
                d.set_item("children", PyList::empty(py))?;
            }
            Expr::Current => {
                d.set_item("type", "current")?;
                d.set_item("children", PyList::empty(py))?;
            }
            Expr::Literal(val) => {
                d.set_item("type", "literal")?;
                d.set_item("value", val.to_py(py)?)?;
                d.set_item("children", PyList::empty(py))?;
            }
            Expr::MultiSelectList(nodes) => {
                d.set_item("type", "multi_select_list")?;
                d.set_item("children", children_to_py(py, nodes)?)?;
            }
            Expr::MultiSelectDict(pairs) => {
                d.set_item("type", "multi_select_dict")?;
                let list = PyList::empty(py);
                for (k, v) in pairs {
                    let kv = PyDict::new(py);
                    kv.set_item("type", "key_val_pair")?;
                    let c = PyList::empty(py);
                    c.append(v.to_py_ast(py)?)?;
                    kv.set_item("children", c)?;
                    kv.set_item("value", k)?;
                    list.append(kv)?;
                }
                d.set_item("children", list)?;
            }
            Expr::Or(left, right) => {
                d.set_item("type", "or_expression")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
            }
            Expr::And(left, right) => {
                d.set_item("type", "and_expression")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
            }
            Expr::Not(inner) => {
                d.set_item("type", "not_expression")?;
                let list = PyList::empty(py);
                list.append(inner.to_py_ast(py)?)?;
                d.set_item("children", list)?;
            }
            Expr::Pipe(left, right) => {
                d.set_item("type", "pipe")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
            }
            Expr::Comparator { op, left, right } => {
                d.set_item("type", "comparator")?;
                d.set_item("children", pair_to_py(py, left, right)?)?;
                d.set_item("value", op.as_str())?;
            }
            Expr::Function { name, args } => {
                d.set_item("type", "function_expression")?;
                d.set_item("children", children_to_py(py, args)?)?;
                d.set_item("value", name)?;
            }
            Expr::Expref(inner) => {
                d.set_item("type", "expref")?;
                let list = PyList::empty(py);
                list.append(inner.to_py_ast(py)?)?;
                d.set_item("children", list)?;
            }
        }
        Ok(d)
    }
}

fn children_to_py<'py>(py: Python<'py>, children: &[Expr]) -> PyResult<Bound<'py, PyList>> {
    let list = PyList::empty(py);
    for child in children {
        list.append(child.to_py_ast(py)?)?;
    }
    Ok(list)
}

fn pair_to_py<'py>(py: Python<'py>, left: &Expr, right: &Expr) -> PyResult<Bound<'py, PyList>> {
    let list = PyList::empty(py);
    list.append(left.to_py_ast(py)?)?;
    list.append(right.to_py_ast(py)?)?;
    Ok(list)
}
