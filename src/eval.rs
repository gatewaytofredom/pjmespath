use crate::ast::{CompOp, Expr};
use crate::errors::{
    arity_error, jmespath_type_error, unknown_function_error, variadic_arity_error,
};
use crate::json::py_to_json_compact;
use pyo3::exceptions::{PyAttributeError, PyIndexError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PySlice, PyString};
use std::sync::Arc;

const MAX_EVAL_DEPTH: usize = 512;

#[pyclass(name = "_RustExpression", frozen)]
pub struct RustExpression {
    expr: Arc<Expr>,
    dict_cls: Option<Py<PyAny>>,
    custom_functions: Option<Py<PyAny>>,
}

#[pymethods]
impl RustExpression {
    #[getter]
    fn expression<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        self.expr.to_py_ast(py)
    }

    fn visit<'py>(
        &self,
        py: Python<'py>,
        node: &Bound<'py, PyAny>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let _ = node;
        let dict_cls = self.dict_cls.as_ref().map(|o| o.bind(py).clone());
        let custom_functions = self.custom_functions.as_ref().map(|o| o.bind(py).clone());
        let ctx = EvalContext {
            dict_cls,
            custom_functions,
        };
        eval_expr(py, &self.expr, value, &ctx, 0)
    }
}

pub struct EvalContext<'py> {
    pub dict_cls: Option<Bound<'py, PyAny>>,
    pub custom_functions: Option<Bound<'py, PyAny>>,
}

pub fn eval_expr<'py>(
    py: Python<'py>,
    expr: &Expr,
    value: &Bound<'py, PyAny>,
    ctx: &EvalContext<'py>,
    depth: usize,
) -> PyResult<Bound<'py, PyAny>> {
    if depth > MAX_EVAL_DEPTH {
        return Err(PyRuntimeError::new_err(
            "Maximum JMESPath evaluation depth exceeded",
        ));
    }
    match expr {
        Expr::Identity | Expr::Current => Ok(value.clone()),
        Expr::Literal(lit) => lit.to_py(py),
        Expr::Field(name) => eval_field(py, name, value),
        Expr::Subexpression(children) | Expr::IndexExpression(children) => {
            let mut cur = value.clone();
            for child in children {
                cur = eval_expr(py, child, &cur, ctx, depth + 1)?;
            }
            Ok(cur)
        }
        Expr::Pipe(left, right) => {
            let lval = eval_expr(py, left, value, ctx, depth + 1)?;
            eval_expr(py, right, &lval, ctx, depth + 1)
        }
        Expr::Index(idx) => {
            if !value.is_instance_of::<PyList>() {
                return Ok(py.None().into_bound(py));
            }
            match value.get_item(*idx) {
                Ok(v) => Ok(v),
                Err(e) if e.is_instance_of::<PyIndexError>(py) => Ok(py.None().into_bound(py)),
                Err(e) => Err(e),
            }
        }
        Expr::Slice { start, stop, step } => {
            if !value.is_instance_of::<PyList>() {
                return Ok(py.None().into_bound(py));
            }
            if *step == Some(0) {
                return Err(PyValueError::new_err("slice step cannot be zero"));
            }
            // SAFETY: PySlice_New creates a new Python slice object from valid Option<isize> bounds.
            let py_slice = unsafe {
                let s_obj = match start {
                    Some(v) => (*v).into_pyobject(py)?.into_any().into_ptr(),
                    None => py.None().into_ptr(),
                };
                let e_obj = match stop {
                    Some(v) => (*v).into_pyobject(py)?.into_any().into_ptr(),
                    None => py.None().into_ptr(),
                };
                let st_obj = match step {
                    Some(v) => (*v).into_pyobject(py)?.into_any().into_ptr(),
                    None => py.None().into_ptr(),
                };
                let ptr = pyo3::ffi::PySlice_New(s_obj, e_obj, st_obj);
                pyo3::ffi::Py_DECREF(s_obj);
                pyo3::ffi::Py_DECREF(e_obj);
                pyo3::ffi::Py_DECREF(st_obj);
                Bound::from_owned_ptr_or_err(py, ptr)?.cast_into_unchecked::<PySlice>()
            };
            value.get_item(py_slice)
        }
        Expr::Projection { left, right } => {
            let base = eval_expr(py, left, value, ctx, depth + 1)?;
            if !base.is_instance_of::<PyList>() {
                return Ok(py.None().into_bound(py));
            }
            let collected = PyList::empty(py);
            for item in base.try_iter()? {
                let elem = item?;
                let res = eval_expr(py, right, &elem, ctx, depth + 1)?;
                if !res.is_none() {
                    collected.append(res)?;
                }
            }
            Ok(collected.into_any())
        }
        Expr::ValueProjection { left, right } => {
            let base = eval_expr(py, left, value, ctx, depth + 1)?;
            let values_iter = if let Ok(d) = base.cast::<PyDict>() {
                let collected = PyList::empty(py);
                for v in d.values() {
                    let res = eval_expr(py, right, &v, ctx, depth + 1)?;
                    if !res.is_none() {
                        collected.append(res)?;
                    }
                }
                return Ok(collected.into_any());
            } else {
                match base.call_method0("values") {
                    Ok(v) => v,
                    Err(e) if e.is_instance_of::<PyAttributeError>(py) => {
                        return Ok(py.None().into_bound(py));
                    }
                    Err(e) => return Err(e),
                }
            };
            let collected = PyList::empty(py);
            for item in values_iter.try_iter()? {
                let elem = item?;
                let res = eval_expr(py, right, &elem, ctx, depth + 1)?;
                if !res.is_none() {
                    collected.append(res)?;
                }
            }
            Ok(collected.into_any())
        }
        Expr::FilterProjection {
            left,
            right,
            condition,
        } => {
            let base = eval_expr(py, left, value, ctx, depth + 1)?;
            if !base.is_instance_of::<PyList>() {
                return Ok(py.None().into_bound(py));
            }
            let collected = PyList::empty(py);
            for item in base.try_iter()? {
                let elem = item?;
                let cond_val = eval_expr(py, condition, &elem, ctx, depth + 1)?;
                if !is_jmespath_false(&cond_val)? {
                    let res = eval_expr(py, right, &elem, ctx, depth + 1)?;
                    if !res.is_none() {
                        collected.append(res)?;
                    }
                }
            }
            Ok(collected.into_any())
        }
        Expr::Flatten(inner) => {
            let base = eval_expr(py, inner, value, ctx, depth + 1)?;
            if !base.is_instance_of::<PyList>() {
                return Ok(py.None().into_bound(py));
            }
            let merged = PyList::empty(py);
            for item in base.try_iter()? {
                let elem = item?;
                if elem.is_instance_of::<PyList>() {
                    for sub in elem.try_iter()? {
                        merged.append(sub?)?;
                    }
                } else {
                    merged.append(elem)?;
                }
            }
            Ok(merged.into_any())
        }
        Expr::MultiSelectList(nodes) => {
            if value.is_none() {
                return Ok(py.None().into_bound(py));
            }
            let collected = PyList::empty(py);
            for node in nodes {
                collected.append(eval_expr(py, node, value, ctx, depth + 1)?)?;
            }
            Ok(collected.into_any())
        }
        Expr::MultiSelectDict(pairs) => {
            if value.is_none() {
                return Ok(py.None().into_bound(py));
            }
            if let Some(ref cls) = ctx.dict_cls {
                let collected = cls.call0()?;
                for (k, node) in pairs {
                    let v = eval_expr(py, node, value, ctx, depth + 1)?;
                    collected.set_item(k, v)?;
                }
                Ok(collected)
            } else {
                let collected = PyDict::new(py);
                for (k, node) in pairs {
                    let v = eval_expr(py, node, value, ctx, depth + 1)?;
                    collected.set_item(k, v)?;
                }
                Ok(collected.into_any())
            }
        }
        Expr::Or(left, right) => {
            let matched = eval_expr(py, left, value, ctx, depth + 1)?;
            if is_jmespath_false(&matched)? {
                eval_expr(py, right, value, ctx, depth + 1)
            } else {
                Ok(matched)
            }
        }
        Expr::And(left, right) => {
            let matched = eval_expr(py, left, value, ctx, depth + 1)?;
            if is_jmespath_false(&matched)? {
                Ok(matched)
            } else {
                eval_expr(py, right, value, ctx, depth + 1)
            }
        }
        Expr::Not(inner) => {
            let orig = eval_expr(py, inner, value, ctx, depth + 1)?;
            if is_actual_number(&orig) && orig.eq(0)? {
                return Ok(false.into_pyobject(py)?.to_owned().into_any());
            }
            let truthy = orig.is_truthy()?;
            Ok((!truthy).into_pyobject(py)?.to_owned().into_any())
        }
        Expr::Comparator { op, left, right } => {
            let lval = eval_expr(py, left, value, ctx, depth + 1)?;
            let rval = eval_expr(py, right, value, ctx, depth + 1)?;
            match op {
                CompOp::Eq => {
                    let eq = jmespath_equals(&lval, &rval)?;
                    Ok(eq.into_pyobject(py)?.to_owned().into_any())
                }
                CompOp::Ne => {
                    let eq = jmespath_equals(&lval, &rval)?;
                    Ok((!eq).into_pyobject(py)?.to_owned().into_any())
                }
                CompOp::Lt | CompOp::Lte | CompOp::Gt | CompOp::Gte => {
                    if !(is_comparable(&lval) && is_comparable(&rval)) {
                        return Ok(py.None().into_bound(py));
                    }
                    let res = match op {
                        CompOp::Lt => lval.lt(&rval)?,
                        CompOp::Lte => lval.le(&rval)?,
                        CompOp::Gt => lval.gt(&rval)?,
                        CompOp::Gte => lval.ge(&rval)?,
                        _ => unreachable!(),
                    };
                    Ok(res.into_pyobject(py)?.to_owned().into_any())
                }
            }
        }
        Expr::Expref(inner) => {
            let re = RustExpression {
                expr: Arc::new((**inner).clone()),
                dict_cls: ctx.dict_cls.as_ref().map(|o| o.clone().unbind()),
                custom_functions: ctx.custom_functions.as_ref().map(|o| o.clone().unbind()),
            };
            Ok(Py::new(py, re)?.into_bound(py).into_any())
        }
        Expr::Function { name, args } => eval_function(py, name, args, value, ctx, depth + 1),
    }
}

#[inline]
fn eval_field<'py>(
    py: Python<'py>,
    name: &str,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if let Ok(d) = value.cast::<PyDict>() {
        return match d.get_item(name)? {
            Some(v) => Ok(v),
            None => Ok(py.None().into_bound(py)),
        };
    }
    match value.call_method1("get", (name,)) {
        Ok(v) => Ok(v),
        Err(e) if e.is_instance_of::<PyAttributeError>(py) => Ok(py.None().into_bound(py)),
        Err(e) => Err(e),
    }
}

#[inline]
fn is_actual_number(val: &Bound<'_, PyAny>) -> bool {
    if val.is_instance_of::<PyBool>() {
        return false;
    }
    if val.is_instance_of::<PyInt>() || val.is_instance_of::<PyFloat>() {
        return true;
    }
    if val.is_none()
        || val.is_instance_of::<PyString>()
        || val.is_instance_of::<PyList>()
        || val.is_instance_of::<PyDict>()
    {
        return false;
    }
    let py = val.py();
    if let Ok(numbers) = py.import("numbers") {
        if let Ok(num_cls) = numbers.getattr("Number") {
            return val.is_instance(&num_cls).unwrap_or(false);
        }
    }
    false
}

#[inline]
fn is_comparable(val: &Bound<'_, PyAny>) -> bool {
    is_actual_number(val) || val.is_instance_of::<PyString>()
}

fn is_special_number_case(x: &Bound<'_, PyAny>, y: &Bound<'_, PyAny>) -> PyResult<bool> {
    if is_actual_number(x) && (x.eq(0)? || x.eq(1)?) {
        return Ok(y.is_instance_of::<PyBool>());
    }
    if is_actual_number(y) && (y.eq(0)? || y.eq(1)?) {
        return Ok(x.is_instance_of::<PyBool>());
    }
    Ok(false)
}

fn jmespath_equals(x: &Bound<'_, PyAny>, y: &Bound<'_, PyAny>) -> PyResult<bool> {
    if is_special_number_case(x, y)? {
        Ok(false)
    } else {
        x.eq(y)
    }
}

fn is_jmespath_false(val: &Bound<'_, PyAny>) -> PyResult<bool> {
    if val.is_none() {
        return Ok(true);
    }
    if val.is_instance_of::<PyBool>() {
        return Ok(!val.extract::<bool>()?);
    }
    if let Ok(s) = val.cast::<PyString>() {
        return s.is_empty();
    }
    if let Ok(l) = val.cast::<PyList>() {
        return Ok(l.is_empty());
    }
    if let Ok(d) = val.cast::<PyDict>() {
        return Ok(d.is_empty());
    }
    // Fallback for custom subclasses / sequences
    if is_actual_number(val) {
        return Ok(false);
    }
    if val.eq("")? {
        return Ok(true);
    }
    Ok(false)
}

fn jmespath_type_name(val: &Bound<'_, PyAny>) -> &'static str {
    if val.is_instance_of::<PyBool>() {
        "boolean"
    } else if val.is_instance_of::<PyList>() {
        "array"
    } else if val.is_instance_of::<PyDict>() {
        "object"
    } else if val.is_none() {
        "null"
    } else if val.is_instance_of::<PyString>() {
        "string"
    } else if val.is_instance_of::<PyInt>() || val.is_instance_of::<PyFloat>() {
        "number"
    } else if val.is_instance_of::<RustExpression>() {
        "expref"
    } else {
        "unknown"
    }
}

fn check_arity(py: Python<'_>, name: &str, expected: usize, actual: usize) -> PyResult<()> {
    if actual != expected {
        return Err(arity_error(py, expected, actual, name));
    }
    Ok(())
}

fn check_variadic_arity(
    py: Python<'_>,
    name: &str,
    min_expected: usize,
    actual: usize,
) -> PyResult<()> {
    if actual < min_expected {
        return Err(variadic_arity_error(py, min_expected, actual, name));
    }
    Ok(())
}

fn require_type(
    py: Python<'_>,
    func_name: &str,
    val: &Bound<'_, PyAny>,
    allowed: &[&str],
) -> PyResult<()> {
    let actual = jmespath_type_name(val);
    let ok = allowed.iter().any(|t| {
        let base = t.split('-').next().unwrap_or(t);
        base == actual
    });
    if !ok {
        return Err(jmespath_type_error(py, func_name, val, actual, allowed));
    }
    Ok(())
}

fn eval_function<'py>(
    py: Python<'py>,
    name: &str,
    args: &[Expr],
    value: &Bound<'py, PyAny>,
    ctx: &EvalContext<'py>,
    depth: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let mut resolved = Vec::with_capacity(args.len());
    for arg in args {
        resolved.push(eval_expr(py, arg, value, ctx, depth)?);
    }

    if let Some(ref custom) = ctx.custom_functions {
        let py_args = PyList::new(py, &resolved)?;
        return custom.call_method1("call_function", (name, py_args));
    }

    match name {
        "abs" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["number"])?;
            resolved[0].abs()
        }
        "avg" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["array-number"])?;
            let list = resolved[0].cast::<PyList>()?;
            for item in list.iter() {
                if !is_actual_number(&item) {
                    let tn = item.get_type().name()?.to_string();
                    return Err(jmespath_type_error(py, name, &item, &tn, &["array-number"]));
                }
            }
            let n = list.len();
            if n == 0 {
                return Ok(py.None().into_bound(py));
            }
            let mut sum = 0.0f64;
            for item in list.iter() {
                sum += item.extract::<f64>()?;
            }
            Ok((sum / (n as f64)).into_pyobject(py)?.into_any())
        }
        "not_null" => {
            check_variadic_arity(py, name, 1, resolved.len())?;
            for item in resolved {
                if !item.is_none() {
                    return Ok(item);
                }
            }
            Ok(py.None().into_bound(py))
        }
        "to_array" => {
            check_arity(py, name, 1, resolved.len())?;
            if resolved[0].is_instance_of::<PyList>() {
                Ok(resolved[0].clone())
            } else {
                let list = PyList::empty(py);
                list.append(&resolved[0])?;
                Ok(list.into_any())
            }
        }
        "to_string" => {
            check_arity(py, name, 1, resolved.len())?;
            if resolved[0].is_instance_of::<PyString>() {
                Ok(resolved[0].clone())
            } else {
                let s = py_to_json_compact(&resolved[0])?;
                Ok(s.into_pyobject(py)?.into_any())
            }
        }
        "to_number" => {
            check_arity(py, name, 1, resolved.len())?;
            let arg = &resolved[0];
            if arg.is_none()
                || arg.is_instance_of::<PyBool>()
                || arg.is_instance_of::<PyList>()
                || arg.is_instance_of::<PyDict>()
            {
                return Ok(py.None().into_bound(py));
            }
            if arg.is_instance_of::<PyInt>() || arg.is_instance_of::<PyFloat>() {
                return Ok(arg.clone());
            }
            let builtins = py.import("builtins")?;
            if let Ok(i) = builtins.call_method1("int", (arg,)) {
                return Ok(i);
            }
            if let Ok(f) = builtins.call_method1("float", (arg,)) {
                return Ok(f);
            }
            Ok(py.None().into_bound(py))
        }
        "contains" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["array", "string"])?;
            let res = resolved[0].contains(&resolved[1])?;
            Ok(res.into_pyobject(py)?.to_owned().into_any())
        }
        "length" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["string", "array", "object"])?;
            let len = resolved[0].len()?;
            Ok(len.into_pyobject(py)?.into_any())
        }
        "ends_with" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["string"])?;
            require_type(py, name, &resolved[1], &["string"])?;
            let s = resolved[0].cast::<PyString>()?.to_cow()?;
            let suffix = resolved[1].cast::<PyString>()?.to_cow()?;
            Ok(s.ends_with(suffix.as_ref())
                .into_pyobject(py)?
                .to_owned()
                .into_any())
        }
        "starts_with" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["string"])?;
            require_type(py, name, &resolved[1], &["string"])?;
            let s = resolved[0].cast::<PyString>()?.to_cow()?;
            let prefix = resolved[1].cast::<PyString>()?.to_cow()?;
            Ok(s.starts_with(prefix.as_ref())
                .into_pyobject(py)?
                .to_owned()
                .into_any())
        }
        "reverse" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["array", "string"])?;
            if let Ok(s) = resolved[0].cast::<PyString>() {
                let rev: String = s.to_cow()?.chars().rev().collect();
                Ok(rev.into_pyobject(py)?.into_any())
            } else {
                let list = resolved[0].cast::<PyList>()?;
                let out = PyList::empty(py);
                for i in (0..list.len()).rev() {
                    out.append(list.get_item(i)?)?;
                }
                Ok(out.into_any())
            }
        }
        "ceil" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["number"])?;
            let math = py.import("math")?;
            math.call_method1("ceil", (&resolved[0],))
        }
        "floor" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["number"])?;
            let math = py.import("math")?;
            math.call_method1("floor", (&resolved[0],))
        }
        "join" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["string"])?;
            require_type(py, name, &resolved[1], &["array-string"])?;
            let sep = resolved[0].cast::<PyString>()?;
            let list = resolved[1].cast::<PyList>()?;
            for item in list.iter() {
                if !item.is_instance_of::<PyString>() {
                    let tn = item.get_type().name()?.to_string();
                    return Err(jmespath_type_error(py, name, &item, &tn, &["array-string"]));
                }
            }
            sep.call_method1("join", (list,))
        }
        "map" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["expref"])?;
            require_type(py, name, &resolved[1], &["array"])?;
            let expref = resolved[0].cast::<RustExpression>()?.get();
            let list = resolved[1].cast::<PyList>()?;
            let out = PyList::empty(py);
            for item in list.iter() {
                out.append(eval_expr(py, &expref.expr, &item, ctx, depth + 1)?)?;
            }
            Ok(out.into_any())
        }
        "max" => eval_min_max(py, name, &resolved, true),
        "min" => eval_min_max(py, name, &resolved, false),
        "merge" => {
            check_variadic_arity(py, name, 1, resolved.len())?;
            for item in &resolved {
                require_type(py, name, item, &["object"])?;
            }
            let merged = PyDict::new(py);
            for item in resolved {
                let d = item.cast::<PyDict>()?;
                merged.update(d.as_mapping())?;
            }
            Ok(merged.into_any())
        }
        "sort" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["array-string", "array-number"])?;
            let list = resolved[0].cast::<PyList>()?;
            validate_homogeneous_array(py, name, list, &["array-string", "array-number"])?;
            let builtins = py.import("builtins")?;
            builtins.call_method1("sorted", (list,))
        }
        "sum" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["array-number"])?;
            let list = resolved[0].cast::<PyList>()?;
            for item in list.iter() {
                if !is_actual_number(&item) {
                    let tn = item.get_type().name()?.to_string();
                    return Err(jmespath_type_error(py, name, &item, &tn, &["array-number"]));
                }
            }
            let builtins = py.import("builtins")?;
            builtins.call_method1("sum", (list,))
        }
        "keys" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["object"])?;
            let d = resolved[0].cast::<PyDict>()?;
            Ok(d.keys().into_any())
        }
        "values" => {
            check_arity(py, name, 1, resolved.len())?;
            require_type(py, name, &resolved[0], &["object"])?;
            let d = resolved[0].cast::<PyDict>()?;
            Ok(d.values().into_any())
        }
        "type" => {
            check_arity(py, name, 1, resolved.len())?;
            Ok(jmespath_type_name(&resolved[0])
                .into_pyobject(py)?
                .into_any())
        }
        "sort_by" => {
            check_arity(py, name, 2, resolved.len())?;
            require_type(py, name, &resolved[0], &["array"])?;
            require_type(py, name, &resolved[1], &["expref"])?;
            let list = resolved[0].cast::<PyList>()?;
            if list.is_empty() {
                return Ok(list.clone().into_any());
            }
            let expref = resolved[1].cast::<RustExpression>()?.get();
            let first_elem = list.get_item(0)?;
            let first_key = eval_expr(py, &expref.expr, &first_elem, ctx, depth + 1)?;
            let req_type = jmespath_type_name(&first_key);
            if req_type != "number" && req_type != "string" {
                return Err(jmespath_type_error(
                    py,
                    name,
                    &first_elem,
                    req_type,
                    &["string", "number"],
                ));
            }
            let mut keyed: Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)> =
                Vec::with_capacity(list.len());
            keyed.push((first_key, first_elem));
            for item in list.iter().skip(1) {
                let k = eval_expr(py, &expref.expr, &item, ctx, depth + 1)?;
                let kt = jmespath_type_name(&k);
                if kt != req_type {
                    return Err(jmespath_type_error(py, name, &k, kt, &[req_type]));
                }
                keyed.push((k, item));
            }
            keyed.sort_by(|a, b| {
                if a.0.lt(&b.0).unwrap_or(false) {
                    std::cmp::Ordering::Less
                } else if a.0.gt(&b.0).unwrap_or(false) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            });
            let out = PyList::empty(py);
            for (_, v) in keyed {
                out.append(v)?;
            }
            Ok(out.into_any())
        }
        "min_by" => eval_min_max_by(py, name, &resolved, ctx, depth, false),
        "max_by" => eval_min_max_by(py, name, &resolved, ctx, depth, true),
        _ => Err(unknown_function_error(py, name)),
    }
}

fn validate_homogeneous_array(
    py: Python<'_>,
    func_name: &str,
    list: &Bound<'_, PyList>,
    expected: &[&str],
) -> PyResult<()> {
    if list.is_empty() {
        return Ok(());
    }
    let first = list.get_item(0)?;
    let want_str = if first.is_instance_of::<PyString>() {
        true
    } else if is_actual_number(&first) {
        false
    } else {
        let tn = first.get_type().name()?.to_string();
        return Err(jmespath_type_error(py, func_name, &first, &tn, expected));
    };
    for item in list.iter().skip(1) {
        let ok = if want_str {
            item.is_instance_of::<PyString>()
        } else {
            is_actual_number(&item)
        };
        if !ok {
            let tn = item.get_type().name()?.to_string();
            return Err(jmespath_type_error(py, func_name, &item, &tn, expected));
        }
    }
    Ok(())
}

fn eval_min_max<'py>(
    py: Python<'py>,
    name: &str,
    resolved: &[Bound<'py, PyAny>],
    is_max: bool,
) -> PyResult<Bound<'py, PyAny>> {
    check_arity(py, name, 1, resolved.len())?;
    require_type(py, name, &resolved[0], &["array-number", "array-string"])?;
    let list = resolved[0].cast::<PyList>()?;
    validate_homogeneous_array(py, name, list, &["array-number", "array-string"])?;
    if list.is_empty() {
        return Ok(py.None().into_bound(py));
    }
    let builtins = py.import("builtins")?;
    builtins.call_method1(if is_max { "max" } else { "min" }, (list,))
}

fn eval_min_max_by<'py>(
    py: Python<'py>,
    name: &str,
    resolved: &[Bound<'py, PyAny>],
    ctx: &EvalContext<'py>,
    depth: usize,
    is_max: bool,
) -> PyResult<Bound<'py, PyAny>> {
    check_arity(py, name, 2, resolved.len())?;
    require_type(py, name, &resolved[0], &["array"])?;
    require_type(py, name, &resolved[1], &["expref"])?;
    let list = resolved[0].cast::<PyList>()?;
    if list.is_empty() {
        return Ok(py.None().into_bound(py));
    }
    let expref = resolved[1].cast::<RustExpression>()?.get();
    let mut best_elem = list.get_item(0)?;
    let mut best_key = eval_expr(py, &expref.expr, &best_elem, ctx, depth + 1)?;
    let bt = jmespath_type_name(&best_key);
    if bt != "number" && bt != "string" {
        return Err(jmespath_type_error(
            py,
            name,
            &best_key,
            bt,
            &["number", "string"],
        ));
    }
    for item in list.iter().skip(1) {
        let k = eval_expr(py, &expref.expr, &item, ctx, depth + 1)?;
        let kt = jmespath_type_name(&k);
        if kt != "number" && kt != "string" {
            return Err(jmespath_type_error(py, name, &k, kt, &["number", "string"]));
        }
        let better = if is_max {
            k.gt(&best_key)?
        } else {
            k.lt(&best_key)?
        };
        if better {
            best_key = k;
            best_elem = item;
        }
    }
    Ok(best_elem)
}
