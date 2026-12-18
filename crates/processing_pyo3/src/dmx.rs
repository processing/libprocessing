use bevy::prelude::Entity;
use processing::prelude::{error::ProcessingError, *};
use pyo3::{
    exceptions::{PyIndexError, PyRuntimeError, PyValueError},
    prelude::*,
};

fn error(e: ProcessingError) -> PyErr {
    match e {
        ProcessingError::DmxChannelRange(..) => PyIndexError::new_err(e.to_string()),
        ProcessingError::DmxOpenFailed(_) => PyValueError::new_err(e.to_string()),
        _ => PyRuntimeError::new_err(e.to_string()),
    }
}

/// One universe of buffered channels, numbered 1 to 512.
#[pyclass(module = "processing_py.dmx", subclass, unsendable)]
pub struct Dmx {
    entity: Option<Entity>,
}

impl Dmx {
    fn output(&self) -> PyResult<Entity> {
        self.entity
            .ok_or_else(|| PyRuntimeError::new_err("DMX output is closed"))
    }
}

#[pymethods]
impl Dmx {
    fn __getitem__(&self, channel: u16) -> PyResult<u8> {
        dmx_get(self.output()?, channel).map_err(error)
    }

    fn __setitem__(&self, channel: u16, value: u8) -> PyResult<()> {
        dmx_write(self.output()?, channel, &[value]).map_err(error)
    }

    /// Write consecutive values starting at channel.
    fn write(&self, channel: u16, values: Vec<u8>) -> PyResult<()> {
        dmx_write(self.output()?, channel, &values).map_err(error)
    }

    fn clear(&self) -> PyResult<()> {
        dmx_clear(self.output()?).map_err(error)
    }

    /// Send the current universe once.
    fn send(&self) -> PyResult<()> {
        dmx_send(self.output()?).map_err(error)
    }

    fn stop(&mut self) -> PyResult<()> {
        if let Some(entity) = self.entity.take() {
            dmx_destroy(entity).map_err(error)?;
        }
        Ok(())
    }
}

impl Drop for Dmx {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

/// Art-Net unicast output. Universes start at 0.
#[pyclass(module = "processing_py.dmx", extends = Dmx, unsendable)]
pub struct ArtNet;

#[pymethods]
impl ArtNet {
    #[new]
    #[pyo3(signature = (host, universe=0))]
    fn new(host: &str, universe: u16) -> PyResult<PyClassInitializer<Self>> {
        let entity = dmx_artnet(host, universe).map_err(error)?;
        Ok(PyClassInitializer::from(Dmx {
            entity: Some(entity),
        })
        .add_subclass(Self))
    }
}

/// sACN output. Omit host for multicast. Universes start at 1.
#[pyclass(module = "processing_py.dmx", extends = Dmx, unsendable)]
pub struct Sacn;

#[pymethods]
impl Sacn {
    #[new]
    #[pyo3(signature = (universe=1, *, host=None, priority=100))]
    fn new(universe: u16, host: Option<&str>, priority: u8) -> PyResult<PyClassInitializer<Self>> {
        let entity = dmx_sacn(universe, host, priority).map_err(error)?;
        Ok(PyClassInitializer::from(Dmx {
            entity: Some(entity),
        })
        .add_subclass(Self))
    }
}
