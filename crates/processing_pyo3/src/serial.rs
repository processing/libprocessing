use std::cell::RefCell;

use bevy::prelude::Entity;
use processing::prelude::*;
use pyo3::{
    exceptions::PyRuntimeError,
    prelude::*,
    types::{PyBytes, PyWeakrefMethods, PyWeakrefReference},
};

thread_local! {
    pub(crate) static PORTS: RefCell<Vec<Py<PyWeakrefReference>>> = const { RefCell::new(Vec::new()) };
}

fn err(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(e.to_string())
}

pub fn dispatch(locals: &Bound<'_, PyAny>) -> PyResult<()> {
    let Ok(callback) = locals.get_item("serial_event") else {
        return Ok(());
    };
    if !callback.is_callable() {
        return Ok(());
    }
    // Callbacks can open or close ports.
    let ports = PORTS.with_borrow(|ports| {
        ports
            .iter()
            .filter_map(|p| p.bind(locals.py()).upgrade())
            .collect::<Vec<_>>()
    });
    for port in ports {
        let entity = port.cast::<Serial>()?.borrow().entity;
        if let Some(entity) = entity
            && serial_take_ready(entity).map_err(err)?
        {
            callback.call1((port,))?;
        }
    }
    Ok(())
}

/// Input calls serial_event(port) on the sketch thread.
#[pyclass(unsendable, weakref)]
pub struct Serial {
    entity: Option<Entity>,
}

impl Serial {
    fn port(&self) -> PyResult<Entity> {
        self.entity.ok_or_else(|| err("serial port is closed"))
    }
}

#[pymethods]
impl Serial {
    #[new]
    #[pyo3(signature = (name, baud_rate=9600, parity="N", data_bits=8, stop_bits=1))]
    fn new(
        py: Python<'_>,
        name: &str,
        baud_rate: u32,
        parity: &str,
        data_bits: u8,
        stop_bits: u8,
    ) -> PyResult<Py<Self>> {
        let port = serial_create_with_format(name, baud_rate, parity, data_bits, stop_bits)
            .map_err(err)?;
        let obj = Py::new(py, Self { entity: Some(port) })?;
        let weak = PyWeakrefReference::new(obj.bind(py).as_any())?.unbind();
        PORTS.with_borrow_mut(|ports| {
            ports.retain(|p| p.bind(py).upgrade().is_some());
            ports.push(weak);
        });
        Ok(obj)
    }

    #[staticmethod]
    fn list() -> PyResult<Vec<String>> {
        serial_list().map_err(err)
    }

    fn active(&self) -> PyResult<bool> {
        self.entity
            .map_or(Ok(false), |port| serial_active(port).map_err(err))
    }

    fn error(&self) -> PyResult<Option<String>> {
        Ok(match serial_status(self.port()?).map_err(err)? {
            SerialStatus::Connected => None,
            SerialStatus::Disconnected(reason) => Some(reason),
        })
    }

    fn available(&self) -> PyResult<usize> {
        serial_available(self.port()?).map_err(err)
    }
    fn buffer(&self, size: usize) -> PyResult<()> {
        serial_buffer(self.port()?, size).map_err(err)
    }
    fn buffer_until(&self, delimiter: u8) -> PyResult<()> {
        serial_buffer_until(self.port()?, delimiter).map_err(err)
    }
    fn take_ready(&self) -> PyResult<bool> {
        serial_take_ready(self.port()?).map_err(err)
    }
    fn read(&self) -> PyResult<Option<u8>> {
        serial_read(self.port()?).map_err(err)
    }
    fn last(&self) -> PyResult<Option<u8>> {
        serial_last(self.port()?).map_err(err)
    }
    fn clear(&self) -> PyResult<()> {
        serial_clear(self.port()?).map_err(err)
    }

    #[pyo3(signature = (maximum=None))]
    fn read_bytes<'py>(
        &self,
        py: Python<'py>,
        maximum: Option<usize>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let bytes =
            serial_read_bytes_max(self.port()?, maximum.unwrap_or(usize::MAX)).map_err(err)?;
        Ok(PyBytes::new(py, &bytes))
    }

    fn read_bytes_until<'py>(
        &self,
        py: Python<'py>,
        delimiter: u8,
    ) -> PyResult<Option<Bound<'py, PyBytes>>> {
        Ok(serial_read_bytes_until(self.port()?, delimiter)
            .map_err(err)?
            .map(|bytes| PyBytes::new(py, &bytes)))
    }

    fn write(&self, data: &[u8]) -> PyResult<()> {
        serial_write(self.port()?, data).map_err(err)
    }

    fn stop(&mut self) -> PyResult<()> {
        if let Some(port) = self.entity.take() {
            serial_destroy(port).map_err(err)?;
        }
        Ok(())
    }
}

impl Drop for Serial {
    fn drop(&mut self) {
        if let Some(port) = self.entity.take() {
            let _ = serial_destroy(port);
        }
    }
}
