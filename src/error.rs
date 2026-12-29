//! Our error types for the XY PSUs.

use thiserror::Error;

use crate::{preset::PresetEncodingError, scaling::ScalingError};

pub type Result<T, I> = core::result::Result<T, Error<I>>;

/// Custom error type for Sinilink XY PSU communications.
#[derive(Error, Debug)]
pub enum Error<I: embedded_io::Error> {
    #[error("Serial communication error: {0}")]
    SerialError(#[source] I),
    #[error("Modbus protocol error: {0}")]
    ModbusError(rmodbus::ErrorKind),
    #[error("Communication timeout")]
    Timeout,
    #[error("Unexpected end of stream while reading Modbus response")]
    UnexpectedEof,
    #[error("Invalid range")]
    InvalidRange,
    #[error("Invalid modbus response received")]
    InvalidResponse,
    #[error("Buffer capacity exceeded")]
    BufferError,
    #[error("Value exceeded the representable integer or register range.")]
    IntTooBig,
    #[error("Invalid scaling factor configuration: {0}")]
    InvalidScaling(ScalingError),
    #[error("Unknown PSU product model ID: 0x{0:04X} ({0})")]
    UnknownModel(u16),
    #[error(
        "Scaling factors not available for this PSU model. You can use set_scaling_factors() or raw Modbus methods instead."
    )]
    ScalingNotAvailable,
    #[error("Other, non-descriptive error...")]
    Other,
}

impl<I: embedded_io::Error> From<rmodbus::ErrorKind> for Error<I> {
    fn from(err: rmodbus::ErrorKind) -> Self {
        Error::ModbusError(err)
    }
}

impl<I: embedded_io::Error> From<core::num::TryFromIntError> for Error<I> {
    fn from(_value: core::num::TryFromIntError) -> Self {
        Error::IntTooBig
    }
}

impl<I: embedded_io::Error> From<ScalingError> for Error<I> {
    fn from(err: ScalingError) -> Self {
        match err {
            ScalingError::ZeroDivisor => Error::InvalidScaling(err),
            ScalingError::OutOfRange => Error::IntTooBig,
        }
    }
}

impl<I: embedded_io::Error> From<PresetEncodingError> for Error<I> {
    fn from(err: PresetEncodingError) -> Self {
        match err {
            PresetEncodingError::Scaling(s) => s.into(),
            PresetEncodingError::DurationOutOfRange
            | PresetEncodingError::SubMinuteDurationUnsupported
            | PresetEncodingError::InvalidTemperature
            | PresetEncodingError::ThresholdBelowResolution => Error::InvalidRange,
        }
    }
}
