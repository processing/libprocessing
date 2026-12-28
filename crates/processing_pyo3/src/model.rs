use pyo3::{exceptions::PyTypeError, prelude::*};

/// Module attribute holding what `setup()` returned.
pub(crate) const ATTR: &str = "_model";

fn get<'py>(module: &Bound<'py, PyModule>) -> Option<Bound<'py, PyAny>> {
    module.getattr(ATTR).ok().filter(|model| !model.is_none())
}

fn replace(module: &Bound<'_, PyModule>, returned: Bound<'_, PyAny>) -> PyResult<()> {
    if returned.is_none() {
        return Ok(());
    }
    module.setattr(ATTR, returned)
}

pub(crate) fn clear(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.setattr(ATTR, module.py().None())
}

/// The fewest and most positional arguments `callback` takes.
fn positional(callback: &Bound<'_, PyAny>) -> PyResult<(usize, usize)> {
    let inspect = PyModule::import(callback.py(), "inspect")?;
    // some builtins have no signature
    let Ok(signature) = inspect.call_method1("signature", (callback,)) else {
        return Ok((0, 0));
    };
    let parameter = inspect.getattr("Parameter")?;
    let (mut fewest, mut most) = (0, 0);
    for param in signature
        .getattr("parameters")?
        .call_method0("values")?
        .try_iter()?
    {
        let param = param?;
        let kind = param.getattr("kind")?;
        if kind.eq(parameter.getattr("VAR_POSITIONAL")?)? {
            most = usize::MAX;
        } else if kind.eq(parameter.getattr("POSITIONAL_ONLY")?)?
            || kind.eq(parameter.getattr("POSITIONAL_OR_KEYWORD")?)?
        {
            most = most.saturating_add(1);
            if param.getattr("default")?.is(&parameter.getattr("empty")?) {
                fewest += 1;
            }
        }
    }
    Ok((fewest, most))
}

/// Runs `setup()` and keeps what it returns as the sketch's model.
pub(crate) fn setup(
    module: &Bound<'_, PyModule>,
    setup: &Bound<'_, PyAny>,
    draw: Option<&Bound<'_, PyAny>>,
) -> PyResult<()> {
    let model = setup.call0()?;
    if model.is_none()
        && let Some(draw) = draw
        && positional(draw)?.0 > 0
    {
        return Err(PyTypeError::new_err(
            "draw() takes a model, but setup() didn't return one; end setup() with `return`",
        ));
    }
    module.setattr(ATTR, model)
}

/// Runs `update(model)`, then `draw(model)`. Without a model, only `draw()`.
pub(crate) fn frame(
    module: &Bound<'_, PyModule>,
    update: Option<&Bound<'_, PyAny>>,
    draw: Option<&Bound<'_, PyAny>>,
) -> PyResult<()> {
    if let Some(update) = update.filter(|update| update.is_callable())
        && let Some(model) = get(module)
    {
        let returned = if positional(update)?.1 > 0 {
            update.call1((model,))?
        } else {
            update.call0()?
        };
        replace(module, returned)?;
    }
    if let Some(draw) = draw.filter(|draw| draw.is_callable()) {
        match get(module) {
            Some(model) if positional(draw)?.1 > 0 => draw.call1((model,))?,
            _ => draw.call0()?,
        };
    }
    Ok(())
}

/// Calls an event callback with the model first, if the sketch has one. Returns whether it did.
pub(crate) fn event(
    module: &Bound<'_, PyModule>,
    callback: &Bound<'_, PyAny>,
    event: impl FnOnce() -> PyResult<Py<PyAny>>,
) -> PyResult<bool> {
    let Some(model) = get(module) else {
        return Ok(false);
    };
    let returned = match positional(callback)?.1 {
        0 => callback.call0()?,
        1 => callback.call1((model,))?,
        _ => callback.call1((model, event()?))?,
    };
    replace(module, returned)?;
    Ok(true)
}
