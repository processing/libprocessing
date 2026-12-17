use bevy::prelude::Entity;
use processing::prelude::*;
use pyo3::{
    exceptions::{PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyBool, PyBytes, PyFloat, PyInt, PyList, PyString, PyTuple},
};
use std::net::SocketAddr;

fn runtime_err(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(format!("{e}"))
}

#[pyclass(module = "processing_py.osc", unsendable)]
pub struct Osc {
    entity: Option<Entity>,
}

impl Osc {
    fn endpoint(&self) -> PyResult<Entity> {
        self.entity
            .ok_or_else(|| runtime_err("OSC endpoint is closed"))
    }
}

#[pymethods]
impl Osc {
    #[new]
    #[pyo3(signature = (port=0))]
    fn new(port: u16) -> PyResult<Self> {
        Ok(Self {
            entity: Some(osc_bind(port).map_err(runtime_err)?),
        })
    }

    #[getter]
    fn port(&self) -> PyResult<u16> {
        osc_local_port(self.endpoint()?).map_err(runtime_err)
    }

    fn stop(&mut self) -> PyResult<()> {
        if let Some(entity) = self.entity.take() {
            osc_destroy(entity).map_err(runtime_err)?;
        }
        Ok(())
    }

    #[pyo3(signature = (host, port, address, *args))]
    fn send(
        &self,
        host: &str,
        port: u16,
        address: &str,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<PyOscMessage> {
        let endpoint = self.endpoint()?;
        let args = args
            .iter()
            .map(|a| to_osc_nested(&a, 0))
            .collect::<PyResult<Vec<_>>>()?;
        let peer = osc_send(endpoint, host, port, address, args.clone()).map_err(runtime_err)?;
        Ok(PyOscMessage {
            message: OscMessage {
                addr: address.into(),
                args,
            },
            peer,
        })
    }

    fn read(&self) -> PyResult<Vec<PyOscMessage>> {
        osc_read(self.endpoint()?)
            .map(|messages| messages.into_iter().map(PyOscMessage::from).collect())
            .map_err(runtime_err)
    }
}

impl Drop for Osc {
    fn drop(&mut self) {
        if let Some(entity) = self.entity.take() {
            let _ = osc_destroy(entity);
        }
    }
}

fn to_osc_nested(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<OscType> {
    Ok(if value.is_none() {
        OscType::Nil
    } else if value.is_instance_of::<PyBool>() {
        OscType::Bool(value.extract()?)
    } else if value.is_instance_of::<PyInt>() {
        let i: i64 = value.extract()?;
        i32::try_from(i).map_or(OscType::Long(i), OscType::Int)
    } else if value.is_instance_of::<PyFloat>() {
        // 32-bit floats ("f") are what most OSC software expects.
        OscType::Float(value.extract::<f64>()? as f32)
    } else if let Ok(s) = value.cast::<PyString>() {
        OscType::String(s.to_str()?.to_owned())
    } else if let Ok(b) = value.cast::<PyBytes>() {
        OscType::Blob(b.as_bytes().to_vec())
    } else if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
        if depth == OSC_MAX_NESTING {
            return Err(PyValueError::new_err(format!(
                "can't send lists nested more than {OSC_MAX_NESTING} deep over OSC"
            )));
        }
        let content = value
            .try_iter()?
            .map(|item| to_osc_nested(&item?, depth + 1))
            .collect::<PyResult<Vec<_>>>()?;
        OscType::Array(OscArray { content })
    } else {
        return Err(PyTypeError::new_err(format!(
            "can't send {} over OSC; use int, float, str, bool, bytes, None or a list of those",
            value.get_type().name()?
        )));
    })
}

/// OSC argument -> Python value.
fn to_py<'py>(py: Python<'py>, value: &OscType) -> PyResult<Bound<'py, PyAny>> {
    Ok(match value {
        OscType::Int(i) => i.into_pyobject(py)?.into_any(),
        OscType::Long(i) => i.into_pyobject(py)?.into_any(),
        OscType::Float(f) => f.into_pyobject(py)?.into_any(),
        OscType::Double(d) => d.into_pyobject(py)?.into_any(),
        OscType::String(s) => s.into_pyobject(py)?.into_any(),
        OscType::Char(c) => c.into_pyobject(py)?.into_any(),
        OscType::Blob(b) => PyBytes::new(py, b).into_any(),
        OscType::Bool(b) => b.into_pyobject(py)?.to_owned().into_any(),
        OscType::Nil | OscType::Inf => py.None().into_bound(py),
        OscType::Time(t) => (t.seconds, t.fractional).into_pyobject(py)?.into_any(),
        OscType::Color(c) => (c.red, c.green, c.blue, c.alpha)
            .into_pyobject(py)?
            .into_any(),
        OscType::Midi(m) => (m.port, m.status, m.data1, m.data2)
            .into_pyobject(py)?
            .into_any(),
        OscType::Array(a) => {
            let items = a
                .content
                .iter()
                .map(|v| to_py(py, v))
                .collect::<PyResult<Vec<_>>>()?;
            PyList::new(py, items)?.into_any()
        }
    })
}

/// The OSC type tag character for an argument, e.g. `i` for int.
fn type_tag(value: &OscType, out: &mut String) {
    match value {
        OscType::Int(_) => out.push('i'),
        OscType::Long(_) => out.push('h'),
        OscType::Float(_) => out.push('f'),
        OscType::Double(_) => out.push('d'),
        OscType::String(_) => out.push('s'),
        OscType::Char(_) => out.push('c'),
        OscType::Blob(_) => out.push('b'),
        OscType::Bool(true) => out.push('T'),
        OscType::Bool(false) => out.push('F'),
        OscType::Nil => out.push('N'),
        OscType::Inf => out.push('I'),
        OscType::Time(_) => out.push('t'),
        OscType::Color(_) => out.push('r'),
        OscType::Midi(_) => out.push('m'),
        OscType::Array(a) => {
            out.push('[');
            a.content.iter().for_each(|v| type_tag(v, out));
            out.push(']');
        }
    }
}

/// A message from Osc.read() or Osc.send().
///
/// `address` is the message's address pattern, like `"/mouse"`. `args` are
/// its arguments as Python values, and `typetag` spells out their OSC types,
/// one letter each (`"ffs"` is two floats and a string). `host` and `port`
/// are the other side: who sent it for received messages, where it went for
/// sent ones. `str(msg)` gives a short readable form like `/mouse 0.5 0.25`.
#[pyclass(name = "OscMessage", module = "processing_py.osc", frozen)]
pub struct PyOscMessage {
    message: OscMessage,
    peer: SocketAddr,
}

impl From<ReceivedOscMessage> for PyOscMessage {
    fn from(r: ReceivedOscMessage) -> Self {
        Self {
            message: r.message,
            peer: r.from,
        }
    }
}

#[pymethods]
impl PyOscMessage {
    #[getter]
    fn address(&self) -> &str {
        &self.message.addr
    }

    #[getter]
    fn args<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyList>> {
        let items = self
            .message
            .args
            .iter()
            .map(|v| to_py(py, v))
            .collect::<PyResult<Vec<_>>>()?;
        PyList::new(py, items)
    }

    #[getter]
    fn typetag(&self) -> String {
        let mut tag = String::new();
        self.message.args.iter().for_each(|v| type_tag(v, &mut tag));
        tag
    }

    #[getter]
    fn host(&self) -> String {
        self.peer.ip().to_string()
    }

    #[getter]
    fn port(&self) -> u16 {
        self.peer.port()
    }

    fn __str__(&self) -> String {
        osc_message_text(&self.message)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        Ok(format!(
            "OscMessage(address={:?}, args={}, peer={})",
            self.message.addr,
            self.args(py)?.repr()?,
            self.peer
        ))
    }
}
