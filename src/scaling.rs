//! Scaling factors for different PSU models.
//!
//! Different Sinilink XY-PSU models use different scaling factors for voltage, current,
//! power, capacity, and energy registers. In addition, live telemetry registers (`POWER`,
//! `AH`, `WH`) and preset protection registers (`S-OPP`, `S-OAH`, `S-OWH`) can have
//! different resolutions on the same model (for example, on XY3607F live `POWER` is in
//! 10 mW units while `S-OPP` is in 100 mW units, and live `WH` is in 1 mWh units while
//! `S-OWH` is in 10 mWh units).

use thiserror::Error;

use crate::register::ProductModel;

/// Error returned when scaling conversion fails due to a zero divisor or integer overflow.
#[derive(Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScalingError {
    /// One of the scaling divisors was zero.
    #[error("Scaling divisor must be non-zero")]
    ZeroDivisor,
    /// The converted value exceeded the representable register or integer range.
    #[error("Value out of representable range for this scaling factor")]
    OutOfRange,
}

/// Scaling factors for converting raw register values to and from standard units.
///
/// Separate multipliers are maintained for live telemetry (`measured_*_divisor`) and
/// preset protection thresholds (`power_divisor`, `capacity_divisor`, `energy_divisor`)
/// because Sinilink XY-series firmware uses finer resolution for live readings on several
/// models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalingFactors {
    /// Multiplier for voltage registers (`VSet`, `VOut`, `UIn`, `SLvp`, `SOvp`) to mV.
    pub voltage_divisor: u32,
    /// Multiplier for current registers (`ISet`, `IOut`, `SOcp`) to mA.
    pub current_divisor: u32,
    /// Multiplier for preset over-power protection register (`SOpp`) to mW.
    pub power_divisor: u32,
    /// Multiplier for preset over-capacity protection registers (`SOahL`/`SOahH`) to mAh.
    pub capacity_divisor: u32,
    /// Multiplier for preset over-energy protection registers (`SOwhL`/`SOwhH`) to mWh.
    pub energy_divisor: u32,
    /// Multiplier for live measured power register (`Power`) to mW.
    pub measured_power_divisor: u32,
    /// Multiplier for live measured capacity registers (`AhLow`/`AhHigh`) to mAh.
    pub measured_capacity_divisor: u32,
    /// Multiplier for live measured energy registers (`WhLow`/`WhHigh`) to mWh.
    pub measured_energy_divisor: u32,
}

impl Default for ScalingFactors {
    /// Default to no scaling (all factors = 1).
    fn default() -> Self {
        Self {
            voltage_divisor: 1,
            current_divisor: 1,
            power_divisor: 1,
            capacity_divisor: 1,
            energy_divisor: 1,
            measured_power_divisor: 1,
            measured_capacity_divisor: 1,
            measured_energy_divisor: 1,
        }
    }
}

impl ScalingFactors {
    /// Create a new `ScalingFactors` instance using the same power/capacity/energy divisors
    /// for both preset protection registers and live telemetry registers.
    ///
    /// Use [`Self::with_measurement_divisors`] to specify separate live telemetry divisors,
    /// or [`Self::try_new`] to validate that no divisor is zero.
    pub const fn new(
        voltage_divisor: u32,
        current_divisor: u32,
        power_divisor: u32,
        capacity_divisor: u32,
        energy_divisor: u32,
    ) -> Self {
        Self {
            voltage_divisor,
            current_divisor,
            power_divisor,
            capacity_divisor,
            energy_divisor,
            measured_power_divisor: power_divisor,
            measured_capacity_divisor: capacity_divisor,
            measured_energy_divisor: energy_divisor,
        }
    }

    /// Create a validated `ScalingFactors` instance, returning [`ScalingError::ZeroDivisor`]
    /// if any divisor is zero.
    pub const fn try_new(
        voltage_divisor: u32,
        current_divisor: u32,
        power_divisor: u32,
        capacity_divisor: u32,
        energy_divisor: u32,
    ) -> Result<Self, ScalingError> {
        if voltage_divisor == 0
            || current_divisor == 0
            || power_divisor == 0
            || capacity_divisor == 0
            || energy_divisor == 0
        {
            return Err(ScalingError::ZeroDivisor);
        }
        Ok(Self::new(
            voltage_divisor,
            current_divisor,
            power_divisor,
            capacity_divisor,
            energy_divisor,
        ))
    }

    /// Override the live telemetry divisors (`Power`, `Ah`, `Wh`) separately from preset
    /// protection divisors (`SOpp`, `SOah`, `SOwh`).
    pub const fn with_measurement_divisors(
        mut self,
        measured_power_divisor: u32,
        measured_capacity_divisor: u32,
        measured_energy_divisor: u32,
    ) -> Result<Self, ScalingError> {
        if measured_power_divisor == 0
            || measured_capacity_divisor == 0
            || measured_energy_divisor == 0
        {
            return Err(ScalingError::ZeroDivisor);
        }
        self.measured_power_divisor = measured_power_divisor;
        self.measured_capacity_divisor = measured_capacity_divisor;
        self.measured_energy_divisor = measured_energy_divisor;
        Ok(self)
    }

    #[inline]
    const fn checked_scale_u16_to_u32(raw: u16, factor: u32) -> Result<u32, ScalingError> {
        if factor == 0 {
            return Err(ScalingError::ZeroDivisor);
        }
        match (raw as u32).checked_mul(factor) {
            Some(v) => Ok(v),
            None => Err(ScalingError::OutOfRange),
        }
    }

    #[inline]
    const fn checked_scale_u32_to_u32(raw: u32, factor: u32) -> Result<u32, ScalingError> {
        if factor == 0 {
            return Err(ScalingError::ZeroDivisor);
        }
        match raw.checked_mul(factor) {
            Some(v) => Ok(v),
            None => Err(ScalingError::OutOfRange),
        }
    }

    #[inline]
    const fn checked_unscale_to_u16(value: u32, divisor: u32) -> Result<u16, ScalingError> {
        let Some(raw) = value.checked_div(divisor) else {
            return Err(ScalingError::ZeroDivisor);
        };
        if raw > u16::MAX as u32 {
            return Err(ScalingError::OutOfRange);
        }
        Ok(raw as u16)
    }

    #[inline]
    const fn checked_unscale_to_u32(value: u32, divisor: u32) -> Result<u32, ScalingError> {
        match value.checked_div(divisor) {
            Some(raw) => Ok(raw),
            None => Err(ScalingError::ZeroDivisor),
        }
    }

    /// Convert raw voltage register value to millivolts.
    #[inline]
    pub const fn raw_to_voltage_mv(&self, raw: u16) -> Result<u32, ScalingError> {
        Self::checked_scale_u16_to_u32(raw, self.voltage_divisor)
    }

    /// Convert millivolts to raw voltage register value.
    #[inline]
    pub const fn voltage_mv_to_raw(&self, voltage_mv: u32) -> Result<u16, ScalingError> {
        Self::checked_unscale_to_u16(voltage_mv, self.voltage_divisor)
    }

    /// Convert raw current register value to milliamps.
    #[inline]
    pub const fn raw_to_current_ma(&self, raw: u16) -> Result<u32, ScalingError> {
        Self::checked_scale_u16_to_u32(raw, self.current_divisor)
    }

    /// Convert milliamps to raw current register value.
    #[inline]
    pub const fn current_ma_to_raw(&self, current_ma: u32) -> Result<u16, ScalingError> {
        Self::checked_unscale_to_u16(current_ma, self.current_divisor)
    }

    /// Convert raw preset protection power register (`SOpp`) to milliwatts.
    #[inline]
    pub const fn raw_to_power_mw(&self, raw: u16) -> Result<u32, ScalingError> {
        Self::checked_scale_u16_to_u32(raw, self.power_divisor)
    }

    /// Convert milliwatts to raw preset protection power register (`SOpp`).
    #[inline]
    pub const fn power_mw_to_raw(&self, power_mw: u32) -> Result<u16, ScalingError> {
        Self::checked_unscale_to_u16(power_mw, self.power_divisor)
    }

    /// Convert raw live telemetry power register (`Power`) to milliwatts.
    #[inline]
    pub const fn raw_to_measured_power_mw(&self, raw: u16) -> Result<u32, ScalingError> {
        Self::checked_scale_u16_to_u32(raw, self.measured_power_divisor)
    }

    /// Convert raw preset protection capacity registers (`SOahL`/`SOahH`) to milliamp-hours.
    #[inline]
    pub const fn raw_to_capacity_mah(&self, raw: u32) -> Result<u32, ScalingError> {
        Self::checked_scale_u32_to_u32(raw, self.capacity_divisor)
    }

    /// Convert milliamp-hours to raw preset protection capacity registers (`SOahL`/`SOahH`).
    #[inline]
    pub const fn capacity_mah_to_raw(&self, capacity_mah: u32) -> Result<u32, ScalingError> {
        Self::checked_unscale_to_u32(capacity_mah, self.capacity_divisor)
    }

    /// Convert raw live telemetry capacity registers (`AhLow`/`AhHigh`) to milliamp-hours.
    #[inline]
    pub const fn raw_to_measured_capacity_mah(&self, raw: u32) -> Result<u32, ScalingError> {
        Self::checked_scale_u32_to_u32(raw, self.measured_capacity_divisor)
    }

    /// Convert raw preset protection energy registers (`SOwhL`/`SOwhH`) to milliwatt-hours.
    #[inline]
    pub const fn raw_to_energy_mwh(&self, raw: u32) -> Result<u32, ScalingError> {
        Self::checked_scale_u32_to_u32(raw, self.energy_divisor)
    }

    /// Convert milliwatt-hours to raw preset protection energy registers (`SOwhL`/`SOwhH`).
    #[inline]
    pub const fn energy_mwh_to_raw(&self, energy_mwh: u32) -> Result<u32, ScalingError> {
        Self::checked_unscale_to_u32(energy_mwh, self.energy_divisor)
    }

    /// Convert raw live telemetry energy registers (`WhLow`/`WhHigh`) to milliwatt-hours.
    #[inline]
    pub const fn raw_to_measured_energy_mwh(&self, raw: u32) -> Result<u32, ScalingError> {
        Self::checked_scale_u32_to_u32(raw, self.measured_energy_divisor)
    }
}

impl ProductModel {
    /// Get scaling factors for this product model.
    ///
    /// Returns `Some(ScalingFactors)` for models with known scaling factors,
    /// or `None` for models where the scaling factors have not yet been confirmed.
    ///
    /// # Supported Models
    /// Confirmed protection scaling factors (live telemetry `measured_*` divisors follow the
    /// XY3607F register map for `XY3607F` and preserve raw mAh/mWh telemetry for high-power
    /// models until confirmed on hardware):
    /// - `XY3607F`
    /// - `XY7025`
    /// - `XY12522`
    ///
    /// Experimental (unverified on hardware):
    /// - `XY6020L`
    ///
    /// # For Unknown Models
    ///
    /// If this method returns `None` for your model, you can use
    /// [`crate::psu::XyPsu::set_scaling_factors`] to manually specify scaling factors.
    pub const fn scaling_factors(&self) -> Option<ScalingFactors> {
        match self {
            // XY3607F register table:
            //   Voltage: 0.01 V (10 mV)
            //   Current: 0.001 A (1 mA)
            //   Live POWER: 0.01 W (10 mW); Preset S-OPP: 0.1 W (100 mW)
            //   Live AH / Preset S-OAH: 0.001 Ah (1 mAh)
            //   Live WH: 0.001 Wh (1 mWh); Preset S-OWH: 0.01 Wh (10 mWh)
            ProductModel::XY3607F => Some(ScalingFactors {
                voltage_divisor: 10,
                current_divisor: 1,
                power_divisor: 100,
                capacity_divisor: 1,
                energy_divisor: 10,
                measured_power_divisor: 10,
                measured_capacity_divisor: 1,
                measured_energy_divisor: 1,
            }),
            // Protection scaling checked on hardware; live POWER is 0.1 W (100 mW) and
            // live AH/WH default to 1 mAh / 1 mWh (override via set_scaling_factors if needed).
            ProductModel::XY7025 => Some(ScalingFactors {
                voltage_divisor: 10,
                current_divisor: 10,
                power_divisor: 1000,
                capacity_divisor: 10,
                energy_divisor: 100,
                measured_power_divisor: 100,
                measured_capacity_divisor: 1,
                measured_energy_divisor: 1,
            }),
            // Protection scaling checked on hardware; live POWER is 0.1 W (100 mW) and
            // live AH/WH default to 1 mAh / 1 mWh.
            ProductModel::XY12522 => Some(ScalingFactors {
                voltage_divisor: 10,
                current_divisor: 10,
                power_divisor: 1000,
                capacity_divisor: 10,
                energy_divisor: 100,
                measured_power_divisor: 100,
                measured_capacity_divisor: 1,
                measured_energy_divisor: 1,
            }),
            // Experimental: verify on hardware
            ProductModel::XY6020L => Some(ScalingFactors {
                voltage_divisor: 10,
                current_divisor: 10,
                power_divisor: 1000,
                capacity_divisor: 10,
                energy_divisor: 100,
                measured_power_divisor: 100,
                measured_capacity_divisor: 1,
                measured_energy_divisor: 1,
            }),
            // Unconfirmed models - return None so callers supply manual scaling
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voltage_scaling() {
        let scaling = ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap();

        assert_eq!(scaling.raw_to_voltage_mv(1234), Ok(12340));
        assert_eq!(scaling.voltage_mv_to_raw(12340), Ok(1234));
    }

    #[test]
    fn test_current_scaling() {
        let scaling = ScalingFactors::try_new(10, 10, 100, 10, 10).unwrap();

        assert_eq!(scaling.raw_to_current_ma(500), Ok(5000));
        assert_eq!(scaling.current_ma_to_raw(5000), Ok(500));
    }

    #[test]
    fn test_power_scaling() {
        let scaling = ScalingFactors::try_new(10, 10, 100, 10, 10)
            .unwrap()
            .with_measurement_divisors(10, 1, 1)
            .unwrap();

        // Preset S-OPP uses power_divisor (100 mW), live POWER uses measured_power_divisor (10 mW)
        assert_eq!(scaling.raw_to_power_mw(123), Ok(12300));
        assert_eq!(scaling.power_mw_to_raw(12300), Ok(123));
        assert_eq!(scaling.raw_to_measured_power_mw(123), Ok(1230));
    }

    #[test]
    fn test_xy3607f_split_measurement_vs_protection_scaling() {
        let s = ProductModel::XY3607F.scaling_factors().unwrap();
        // Live POWER: 0.01 W (10 mW) vs S-OPP: 0.1 W (100 mW)
        assert_eq!(s.raw_to_measured_power_mw(125), Ok(1_250));
        assert_eq!(s.raw_to_power_mw(125), Ok(12_500));
        // Live WH: 1 mWh vs S-OWH: 10 mWh
        assert_eq!(s.raw_to_measured_energy_mwh(500), Ok(500));
        assert_eq!(s.raw_to_energy_mwh(500), Ok(5_000));
    }

    #[test]
    fn test_scaling_rejects_zero_divisors_and_overflow() {
        assert_eq!(
            ScalingFactors::try_new(0, 10, 100, 10, 10),
            Err(ScalingError::ZeroDivisor)
        );
        assert_eq!(
            ScalingFactors::try_new(10, 10, 100, 10, 10)
                .unwrap()
                .with_measurement_divisors(0, 1, 1),
            Err(ScalingError::ZeroDivisor)
        );
        let bad = ScalingFactors::new(0, 0, 0, 0, 0);
        assert_eq!(bad.voltage_mv_to_raw(5000), Err(ScalingError::ZeroDivisor));
        assert_eq!(bad.raw_to_voltage_mv(500), Err(ScalingError::ZeroDivisor));
        assert_eq!(bad.capacity_mah_to_raw(500), Err(ScalingError::ZeroDivisor));
        assert_eq!(bad.raw_to_energy_mwh(500), Err(ScalingError::ZeroDivisor));
        assert_eq!(
            bad.raw_to_measured_power_mw(500),
            Err(ScalingError::ZeroDivisor)
        );

        let scaling = ScalingFactors::try_new(10, 1, 1000, 10, 100).unwrap();
        assert_eq!(
            scaling.voltage_mv_to_raw(655_360),
            Err(ScalingError::OutOfRange)
        );
        assert_eq!(
            scaling.current_ma_to_raw(65_536),
            Err(ScalingError::OutOfRange)
        );
        assert_eq!(
            scaling.raw_to_energy_mwh(u32::MAX),
            Err(ScalingError::OutOfRange)
        );
    }

    #[test]
    fn test_known_models_have_scaling() {
        assert!(ProductModel::XY3607F.scaling_factors().is_some());
        assert!(ProductModel::XY7025.scaling_factors().is_some());
        assert!(ProductModel::XY12522.scaling_factors().is_some());
        assert!(ProductModel::XY6020L.scaling_factors().is_some());
    }

    #[test]
    fn test_unknown_models_no_scaling() {
        assert!(ProductModel::XY6506.scaling_factors().is_none());
        assert!(ProductModel::XY6509.scaling_factors().is_none());
    }
}
