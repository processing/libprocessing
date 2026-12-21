use bevy::prelude::Entity;
use processing::prelude::*;
use pyo3::{exceptions::PyRuntimeError, prelude::*};

use crate::graphics::Geometry;

fn runtime_err(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(format!("{e}"))
}

/// A loaded SVG document.
#[pyclass(unsendable)]
pub struct Svg {
    entity: Entity,
}

impl Svg {
    pub fn load(path: &str) -> PyResult<Self> {
        let entity = svg_load(path).map_err(runtime_err)?;
        Ok(Self { entity })
    }
}

#[pymethods]
impl Svg {
    /// The document's width.
    #[getter]
    fn width(&self) -> PyResult<f32> {
        Ok(svg_size(self.entity).map_err(runtime_err)?.0)
    }

    /// The document's height.
    #[getter]
    fn height(&self) -> PyResult<f32> {
        Ok(svg_size(self.entity).map_err(runtime_err)?.1)
    }

    /// The ids of the document's elements, in order.
    fn names(&self) -> PyResult<Vec<String>> {
        svg_names(self.entity).map_err(runtime_err)
    }

    /// A geometry of the whole document, or of the element with id `name`.
    #[pyo3(signature = (name=None))]
    fn geometry(&self, name: Option<&str>) -> PyResult<Geometry> {
        let entity = svg_geometry(self.entity, name).map_err(runtime_err)?;
        Ok(Geometry { entity })
    }

    fn __repr__(&self) -> PyResult<String> {
        let (width, height) = svg_size(self.entity).map_err(runtime_err)?;
        Ok(format!("Svg({width} x {height})"))
    }
}

impl Drop for Svg {
    fn drop(&mut self) {
        let _ = svg_destroy(self.entity);
    }
}
