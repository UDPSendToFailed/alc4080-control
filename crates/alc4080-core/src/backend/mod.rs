use crate::models::{DeviceSnapshot, ImpedanceReading};

pub trait AudioBackend {
    fn snapshot(&self) -> DeviceSnapshot;
    fn read_ohms(&self) -> Result<ImpedanceReading, String>;
}

#[cfg(target_os = "windows")]
pub mod core_audio;
#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(target_os = "windows")]
pub fn default_backend() -> Box<dyn AudioBackend> {
    Box::new(windows::WindowsRtUsbBackend)
}

#[cfg(not(target_os = "windows"))]
pub fn default_backend() -> Box<dyn AudioBackend> {
    compile_error!("alc4080-control currently targets Windows (RtUsbA64.sys + Core Audio) only.");
}
