use pyo3::prelude::*;

/// The GPU and driver the sketch renders with.
#[pyclass(frozen)]
pub struct RendererInfo(pub(crate) processing_render::RendererInfo);

#[pymethods]
impl RendererInfo {
    /// The GPU's name.
    #[getter]
    fn name(&self) -> &str {
        &self.0.name
    }

    /// The graphics API in use, e.g. `"metal"` or `"vulkan"`.
    #[getter]
    fn backend(&self) -> &str {
        &self.0.backend
    }

    /// The kind of GPU, e.g. `"IntegratedGpu"` or `"DiscreteGpu"`.
    #[getter]
    fn device_type(&self) -> &str {
        &self.0.device_type
    }

    #[getter]
    fn driver(&self) -> &str {
        &self.0.driver
    }

    #[getter]
    fn driver_info(&self) -> &str {
        &self.0.driver_info
    }

    /// The GPU vendor's PCI id.
    #[getter]
    fn vendor(&self) -> u32 {
        self.0.vendor
    }

    /// The GPU's PCI device id.
    #[getter]
    fn device(&self) -> u32 {
        self.0.device
    }

    fn __repr__(&self) -> String {
        format!(
            "RendererInfo(name={:?}, backend={:?}, device_type={:?}, driver={:?}, driver_info={:?})",
            self.0.name, self.0.backend, self.0.device_type, self.0.driver, self.0.driver_info
        )
    }
}
