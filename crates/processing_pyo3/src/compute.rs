use bevy::color::ColorToComponents;
use bevy::prelude::Entity;
use processing::prelude::*;
use pyo3::{
    exceptions::{PyIndexError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyBytes, PyFloat, PyInt, PyList, PySlice, PyType, slice::PySliceIndices},
};

use shader_value::ShaderValue;

use crate::color::PyColor;
use crate::material::py_to_shader_value;
use crate::math::{PyVec2, PyVec3, PyVec4};
use crate::shader::Shader;

#[pyclass(unsendable)]
pub struct Buffer {
    pub(crate) entity: Entity,
    element_type: Option<ShaderValue>,
    borrowed: bool,
}

impl Buffer {
    pub(crate) fn from_entity(entity: Entity, element_type: Option<ShaderValue>) -> Self {
        Self {
            entity,
            element_type,
            borrowed: true,
        }
    }

    pub(crate) fn components(&self) -> Option<u32> {
        self.element_type
            .as_ref()
            .and_then(|et| et.byte_size())
            .map(|s| (s / 4) as u32)
    }
}

impl Buffer {
    pub(crate) fn create(size: Option<u64>, data: Option<&Bound<'_, PyAny>>) -> PyResult<Self> {
        let (entity, element_type) = if let Some(data) = data {
            let (bytes, element_type) = shader_values_to_bytes(data)?;
            let entity = match element_type.as_ref().and_then(layout_of) {
                Some(layout) => buffer_create_with_elements(layout, bytes),
                None => buffer_create_with_data(bytes),
            }
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            (entity, element_type)
        } else {
            let entity = buffer_create(size.unwrap_or(0))
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            (entity, None)
        };
        Ok(Self {
            entity,
            element_type,
            borrowed: false,
        })
    }

    /// `count` zeroed elements of a type: `float`, `int`, `Vec2`, `Vec3`, `Vec4` or `Color`.
    pub(crate) fn create_of(element: &Bound<'_, PyAny>, count: u64) -> PyResult<Self> {
        let py = element.py();
        let is = |kind: Bound<'_, PyType>| element.is(&kind);
        let template = if is(py.get_type::<PyFloat>()) {
            ShaderValue::Float(0.0)
        } else if is(py.get_type::<PyInt>()) {
            ShaderValue::Int(0)
        } else if is(py.get_type::<PyVec2>()) {
            ShaderValue::Float2([0.0; 2])
        } else if is(py.get_type::<PyVec3>()) {
            ShaderValue::Float3([0.0; 3])
        } else if is(py.get_type::<PyVec4>()) || is(py.get_type::<PyColor>()) {
            ShaderValue::Float4([0.0; 4])
        } else {
            return Err(PyTypeError::new_err(
                "a buffer holds float, int, Vec2, Vec3, Vec4 or Color elements",
            ));
        };
        let layout = layout_of(&template)
            .ok_or_else(|| PyTypeError::new_err("unsupported element type for buffer"))?;
        let entity =
            buffer_create_with_elements(layout, vec![0; (count * layout.size as u64) as usize])
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self {
            entity,
            element_type: Some(template),
            borrowed: false,
        })
    }
}

#[pymethods]
impl Buffer {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    pub fn __len__(&self) -> usize {
        let size = buffer_size(self.entity).unwrap_or(0) as usize;
        match self.element_type.as_ref().and_then(|et| et.byte_size()) {
            Some(element) => size / element,
            None => size,
        }
    }

    pub fn __getitem__(&self, py: Python<'_>, index: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let Some(ref et) = self.element_type else {
            return Err(PyTypeError::new_err("no element type; write values first"));
        };
        let elem_size = et.byte_size().unwrap() as u64;

        let read = |i: isize| -> PyResult<Bound<'_, PyAny>> {
            let bytes = buffer_read_element(self.entity, i as u64 * elem_size, elem_size)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            let sv = et
                .read_from_bytes(&bytes)
                .ok_or_else(|| PyRuntimeError::new_err("failed to decode element"))?;
            shader_value_to_py(py, &sv)
        };

        if let Ok(i) = index.extract::<isize>() {
            Ok(read(self.normalize_index(i)? as isize)?.into())
        } else if let Ok(slice) = index.cast::<PySlice>() {
            let indices = slice.indices(self.__len__() as isize)?;
            let positions: Vec<isize> = slice_positions(&indices).collect();
            let (Some(&first), Some(&last)) = (positions.iter().min(), positions.iter().max())
            else {
                return Ok(PyList::empty(py).into());
            };
            let bytes = buffer_read_element(
                self.entity,
                first as u64 * elem_size,
                (last - first + 1) as u64 * elem_size,
            )
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            let values = positions
                .iter()
                .map(|&pos| {
                    let start = (pos - first) as usize * elem_size as usize;
                    let sv = et
                        .read_from_bytes(&bytes[start..start + elem_size as usize])
                        .ok_or_else(|| PyRuntimeError::new_err("failed to decode element"))?;
                    shader_value_to_py(py, &sv)
                })
                .collect::<PyResult<Vec<_>>>()?;
            Ok(PyList::new(py, values)?.into())
        } else {
            Err(PyTypeError::new_err("index must be int or slice"))
        }
    }

    pub fn __setitem__(
        &mut self,
        index: &Bound<'_, PyAny>,
        value: &Bound<'_, PyAny>,
    ) -> PyResult<()> {
        if let Ok(i) = index.extract::<isize>() {
            let sv = buffer_element(value)?;
            self.check_element_type(&sv)?;
            let bytes = sv
                .to_bytes()
                .ok_or_else(|| PyTypeError::new_err("unsupported value type for buffer"))?;
            let elem_size = bytes.len() as u64;
            let i = self.normalize_index(i)?;
            buffer_write_element(self.entity, i as u64 * elem_size, bytes)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
        } else if let Ok(slice) = index.cast::<PySlice>() {
            let (src_bytes, element_type) = shader_values_to_bytes(value)?;
            let et = element_type
                .ok_or_else(|| PyTypeError::new_err("unsupported value type for buffer"))?;
            let elem_size = et.byte_size().unwrap() as u64;
            self.check_element_type(&et)?;
            let indices = slice.indices(self.__len__() as isize)?;
            let src_elems = src_bytes.len() as u64 / elem_size;
            if indices.slicelength as u64 != src_elems {
                return Err(PyValueError::new_err(format!(
                    "slice length {} does not match value length {}",
                    indices.slicelength, src_elems
                )));
            }
            if indices.step == 1 {
                if src_bytes.is_empty() {
                    return Ok(());
                }
                return buffer_write_element(
                    self.entity,
                    indices.start as u64 * elem_size,
                    src_bytes,
                )
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")));
            }
            for (pos, chunk) in
                slice_positions(&indices).zip(src_bytes.chunks_exact(elem_size as usize))
            {
                buffer_write_element(self.entity, pos as u64 * elem_size, chunk.to_vec())
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            }
            Ok(())
        } else {
            Err(PyTypeError::new_err("index must be int or slice"))
        }
    }

    pub fn write(&mut self, values: &Bound<'_, PyAny>) -> PyResult<()> {
        // bytes path skips per-element conversion for large uploads
        if let Ok(b) = values.cast::<PyBytes>() {
            return buffer_write(self.entity, b.as_bytes().to_vec())
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")));
        }
        let (bytes, element_type) = shader_values_to_bytes(values)?;
        // a typed buffer also takes its elements as flat components
        if self.element_type.is_none()
            && let Some(element_type) = element_type
            && let Some(layout) = layout_of(&element_type)
        {
            buffer_write_elements(self.entity, layout, bytes)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
            self.element_type = Some(element_type);
            return Ok(());
        }
        buffer_write(self.entity, bytes).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn read<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let data = buffer_read(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        let Some(ref template) = self.element_type else {
            return Ok(PyBytes::new(py, &data).into_any());
        };

        let elem_size = template
            .byte_size()
            .ok_or_else(|| PyRuntimeError::new_err("unsupported element type"))?;

        let values = data
            .chunks_exact(elem_size)
            .map(|chunk| {
                let sv = template
                    .read_from_bytes(chunk)
                    .ok_or_else(|| PyRuntimeError::new_err("failed to decode bytes"))?;
                shader_value_to_py(py, &sv)
            })
            .collect::<PyResult<Vec<_>>>()?;

        Ok(PyList::new(py, values)?.into_any())
    }

    #[pyo3(signature = (op = "sum"))]
    pub fn reduce(&self, op: &str) -> PyResult<f32> {
        use processing::prelude::constants as c;
        use processing_render::particles::reduce::{
            REDUCE_OP_MAX, REDUCE_OP_MIN, REDUCE_OP_SUM, reduce as reduce_buffer,
        };
        let mode = if op.eq_ignore_ascii_case(c::SUM) {
            REDUCE_OP_SUM
        } else if op.eq_ignore_ascii_case(c::MIN) {
            REDUCE_OP_MIN
        } else if op.eq_ignore_ascii_case(c::MAX) {
            REDUCE_OP_MAX
        } else {
            return Err(PyValueError::new_err(format!("reduce: unknown op {op:?}")));
        };
        reduce_buffer(self.entity, mode).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

impl Buffer {
    fn check_element_type(&mut self, sv: &ShaderValue) -> PyResult<()> {
        match &self.element_type {
            Some(existing) if std::mem::discriminant(existing) != std::mem::discriminant(sv) => {
                Err(PyTypeError::new_err(format!(
                    "buffer element type mismatch: expected {existing:?}, got {sv:?}"
                )))
            }
            Some(_) => Ok(()),
            None => {
                if let Some(layout) = layout_of(sv) {
                    buffer_set_layout(self.entity, layout)
                        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                }
                self.element_type = Some(sv.clone());
                Ok(())
            }
        }
    }

    fn normalize_index(&self, i: isize) -> PyResult<usize> {
        let len = self.__len__() as isize;
        let i = if i < 0 { len + i } else { i };
        if i < 0 || i >= len {
            Err(PyIndexError::new_err("buffer index out of range"))
        } else {
            Ok(i as usize)
        }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if !self.borrowed {
            let _ = buffer_destroy(self.entity);
        }
    }
}

/// How elements of `sv`'s type are stored.
fn layout_of(sv: &ShaderValue) -> Option<processing_render::compute::ElementLayout> {
    let components = sv.byte_size()? as u32 / 4;
    Some(processing_render::compute::ElementLayout::of(components))
}

fn slice_positions(indices: &PySliceIndices) -> impl Iterator<Item = isize> + use<> {
    let PySliceIndices {
        start,
        step,
        slicelength,
        ..
    } = *indices;
    (0..slicelength as isize).map(move |i| start + i * step)
}

/// A `Color` is stored as its linear RGBA floats.
fn buffer_element(value: &Bound<'_, PyAny>) -> PyResult<ShaderValue> {
    Ok(match py_to_shader_value(value)? {
        ShaderValue::Color(c) => ShaderValue::Float4(c.to_linear().to_f32_array()),
        sv => sv,
    })
}

fn shader_values_to_bytes(values: &Bound<'_, PyAny>) -> PyResult<(Vec<u8>, Option<ShaderValue>)> {
    let mut bytes = Vec::new();
    let mut element_type: Option<ShaderValue> = None;
    for item in values.try_iter()? {
        let sv = buffer_element(&item?)?;
        if let Some(ref existing) = element_type
            && std::mem::discriminant(existing) != std::mem::discriminant(&sv)
        {
            return Err(PyTypeError::new_err(format!(
                "buffer elements must all share the same type: expected {existing:?}, got {sv:?}"
            )));
        }
        let b = sv
            .to_bytes()
            .ok_or_else(|| PyTypeError::new_err("unsupported value type for buffer"))?;
        element_type.get_or_insert(sv);
        bytes.extend_from_slice(&b);
    }
    Ok((bytes, element_type))
}

fn shader_value_to_py<'py>(py: Python<'py>, sv: &ShaderValue) -> PyResult<Bound<'py, PyAny>> {
    fn list<'py, T: pyo3::IntoPyObject<'py> + Copy>(
        py: Python<'py>,
        xs: &[T],
    ) -> PyResult<Bound<'py, PyAny>> {
        Ok(PyList::new(py, xs.iter().copied())?.into_any())
    }
    match sv {
        ShaderValue::Float(v) => Ok(v.into_pyobject(py)?.into_any()),
        ShaderValue::Int(v) => Ok(v.into_pyobject(py)?.into_any()),
        ShaderValue::UInt(v) => Ok(v.into_pyobject(py)?.into_any()),
        ShaderValue::Float2(v) => list(py, v),
        ShaderValue::Float3(v) => list(py, v),
        ShaderValue::Float4(v) => list(py, v),
        ShaderValue::Int2(v) => list(py, v),
        ShaderValue::Int3(v) => list(py, v),
        ShaderValue::Int4(v) => list(py, v),
        ShaderValue::UInt2(v) => list(py, v),
        ShaderValue::UInt3(v) => list(py, v),
        ShaderValue::UInt4(v) => list(py, v),
        ShaderValue::Mat4(v) => list(py, v),
        ShaderValue::Color(c) => Ok(crate::color::PyColor(*c).into_pyobject(py)?.into_any()),
        ShaderValue::Texture(_)
        | ShaderValue::Buffer(_)
        | ShaderValue::MeshAttribute(..)
        | ShaderValue::MeshIndex(_)
        | ShaderValue::Grid(_) => Err(PyRuntimeError::new_err(
            "cannot convert Texture/Buffer/Mesh*/Grid to Python value",
        )),
    }
}

#[pyclass(unsendable)]
pub struct Compute {
    pub(crate) entity: Entity,
    /// the geometry it reads on every run, kept alive with it
    source: Option<Py<crate::graphics::Geometry>>,
}

impl Compute {
    pub(crate) fn from_entity(entity: Entity) -> Self {
        Self {
            entity,
            source: None,
        }
    }

    pub(crate) fn reading(mut self, geometry: Py<crate::graphics::Geometry>) -> Self {
        self.source = Some(geometry);
        self
    }
}

impl Compute {
    pub(crate) fn create(shader: &Shader) -> PyResult<Self> {
        let entity =
            compute_create(shader.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self::from_entity(entity))
    }
}

pub(crate) fn set_compute_kwargs(
    entity: Entity,
    kwargs: &Bound<'_, pyo3::types::PyDict>,
) -> PyResult<()> {
    for (key, value) in kwargs.iter() {
        let name: String = key.extract()?;
        let value = py_to_shader_value(&value)?;
        compute_set(entity, &name, value).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    }
    Ok(())
}

#[pymethods]
impl Compute {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    #[pyo3(signature = (**kwargs))]
    pub fn set(&self, kwargs: Option<&Bound<'_, pyo3::types::PyDict>>) -> PyResult<()> {
        match kwargs {
            Some(kwargs) => set_compute_kwargs(self.entity, kwargs),
            None => Ok(()),
        }
    }

    pub fn dispatch(&self, x: u32, y: u32, z: u32) -> PyResult<()> {
        compute_dispatch(self.entity, x, y, z).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

impl Drop for Compute {
    fn drop(&mut self) {
        let _ = compute_destroy(self.entity);
    }
}
