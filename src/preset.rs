use fugit::Duration;
use strum::EnumCount;
use strum_macros::EnumCount as EnumCountMacro;
use thiserror::Error;

use crate::{
    error::Error,
    psu::XyPsu,
    register::{State, Temperature, TemperatureUnit},
    scaling::{ScalingError, ScalingFactors},
};

/// Errors that can occur when encoding a preset or protection configuration into Modbus registers.
#[derive(Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetEncodingError {
    /// A value could not be scaled (zero divisor or out-of-range for the target register width).
    #[error(transparent)]
    Scaling(#[from] ScalingError),
    /// Over-time protection hours exceeded `u16::MAX` (65,535 hours).
    #[error("Over-time protection duration exceeds 65,535 hours")]
    DurationOutOfRange,
    /// Over-time protection has 1-minute resolution; non-zero sub-minute seconds cannot be represented.
    #[error("Over-time protection does not support sub-minute seconds")]
    SubMinuteDurationUnsupported,
    /// Protection temperature register cannot encode a zero or negative value when enabled
    /// (raw `0` is the disabled sentinel; use `None` to disable).
    #[error("Enabled protection temperature must be >= 1 in the active unit; use None to disable")]
    InvalidTemperature,
    /// A non-zero protection threshold rounded down to raw `0`, which would silently disable
    /// or zero the protection.
    #[error("Non-zero protection threshold is smaller than the register resolution")]
    ThresholdBelowResolution,
}

/// Use [`XyPresetBuilder`] to create a preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XyPreset {
    /// Index number of this preset group (0 - 9).
    group: PresetGroup,
    /// Output voltage value.
    voltage_setting_mv: u32,
    /// Output current limit value.
    current_setting_ma: u32,
    /// Protection configuration levels.
    protection: ProtectionConfig,
    output_enable: State,
}

impl XyPreset {
    /// Write this preset to the device using adaptive scaling based on PSU model.
    ///
    /// This will automatically detect the PSU model and apply appropriate scaling factors.
    /// Returns `ScalingNotAvailable` error if the model's scaling factors are unknown.
    ///
    /// # For Unknown Models
    ///
    /// If your PSU model has unknown scaling factors, use [`XyPsu::set_scaling_factors`]
    /// to manually specify them before calling this method.
    pub fn write<S: embedded_io::Read + embedded_io::Write, const L: usize>(
        &self,
        interface: &mut XyPsu<S, L>,
    ) -> Result<(), Error<S::Error>> {
        // Ensure scaling is loaded (lazy load on first call)
        let scaling = interface.ensure_scaling()?;
        let unit = interface.get_temperature_unit()?;
        let (start_address, write_buffer) = self.generate_write_data_and_offset(unit, scaling)?;

        interface.write_modbus_bulk(start_address, write_buffer)
    }

    /// Generate write data with scaling factors applied.
    pub fn generate_write_data_and_offset(
        &self,
        temperature_unit: impl Into<TemperatureUnit>,
        scaling: ScalingFactors,
    ) -> Result<(u16, [u16; XyPresetOffsets::COUNT]), PresetEncodingError> {
        use XyPresetOffsets as XPO;

        let temperature_unit = temperature_unit.into();
        let mut write_buffer: [u16; XPO::COUNT] = [0x00; XPO::COUNT];

        write_buffer[XPO::VSet as usize] = scaling.voltage_mv_to_raw(self.voltage_setting_mv)?;
        write_buffer[XPO::ISet as usize] = scaling.current_ma_to_raw(self.current_setting_ma)?;

        let prot_regs = self
            .protection
            .encode_registers(temperature_unit, scaling)?;
        write_buffer[XPO::SLvp as usize..=XPO::SOtp as usize].copy_from_slice(&prot_regs);

        write_buffer[XPO::SIni as usize] = self.output_enable as u16;
        write_buffer[XPO::SEtp as usize] = self
            .protection
            .encode_external_temperature(temperature_unit)?;

        let start_address = XPO::VSet.address_in_group(self.group);
        Ok((start_address, write_buffer))
    }
}

/// Use this type to create a preset.
pub struct XyPresetBuilder {
    /// Index number of this preset group (0 - 9).
    group: Option<PresetGroup>,
    /// Output voltage value.
    voltage_setting_mv: u32,
    /// Output current limit value.
    current_setting_ma: u32,
    /// Protection configuration levels.
    protection: ProtectionConfig,
    /// What state the output should be in when the preset is loaded.
    output_enable: State,
}

#[allow(clippy::derivable_impls)]
impl Default for XyPresetBuilder {
    fn default() -> Self {
        XyPresetBuilder {
            group: None,
            voltage_setting_mv: 0,
            current_setting_ma: 0,
            protection: ProtectionConfig::default(),
            output_enable: State::default(),
        }
    }
}

impl XyPresetBuilder {
    pub fn new(
        group: impl Into<PresetGroup>,
        voltage_mv: u32,
        current_lim_ma: u32,
    ) -> XyPresetBuilder {
        let group_idx = Some(group.into());

        XyPresetBuilder {
            group: group_idx,
            voltage_setting_mv: voltage_mv,
            current_setting_ma: current_lim_ma,
            ..Default::default()
        }
    }

    /// Build the [`XyPreset`].
    pub fn build(self) -> Result<XyPreset, XyPresetBuilderError> {
        if let Some(group_idx) = self.group {
            Ok(XyPreset {
                group: group_idx,
                voltage_setting_mv: self.voltage_setting_mv,
                current_setting_ma: self.current_setting_ma,
                protection: self.protection,
                output_enable: self.output_enable,
            })
        } else {
            Err(XyPresetBuilderError::InvalidGroupIndex)
        }
    }

    /// Set the target preset group.
    pub fn for_group(mut self, group: impl Into<PresetGroup>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Set all protection options at once.
    pub fn with_protections(mut self, protections: ProtectionConfig) -> Self {
        self.protection = protections;
        self
    }

    /// Set output voltage level.
    pub fn with_set_v(mut self, voltage_mv: u32) -> Self {
        self.voltage_setting_mv = voltage_mv;
        self
    }

    /// Set output current limit.
    pub fn with_set_i_lim(mut self, current_ma: u32) -> Self {
        self.current_setting_ma = current_ma;
        self
    }

    /// Set output state when the preset is loaded.
    pub fn with_output(mut self, output_enable: impl Into<State>) -> Self {
        self.output_enable = output_enable.into();
        self
    }

    /// Set under-voltage protection level in preset.
    pub fn with_uvp(mut self, voltage_mv: u32) -> Self {
        self.protection.under_voltage_mv = voltage_mv;
        self
    }

    /// Set over-voltage protection level in preset.
    pub fn with_ovp(mut self, voltage_mv: u32) -> Self {
        self.protection.over_voltage_mv = voltage_mv;
        self
    }

    /// Set over-current protection level in preset.
    pub fn with_ocp(mut self, current_ma: u32) -> Self {
        self.protection.over_current_ma = current_ma;
        self
    }

    /// Set over-power protection level in preset.
    pub fn with_opp(mut self, power_mw: u32) -> Self {
        self.protection.over_power_mw = power_mw;
        self
    }

    /// Set over-time protection level in preset (1-minute resolution).
    pub fn with_ohp(mut self, duration: Duration<u32, 1, 1>) -> Self {
        self.protection.over_time = duration;
        self
    }

    /// Set over-capacity protection level in preset. Units: mAh.
    pub fn with_oahp(mut self, capacity_mah: u32) -> Self {
        self.protection.over_capacity_mah = capacity_mah;
        self
    }

    /// Set over-energy protection level in preset. Units: mWh.
    pub fn with_owhp(mut self, energy_mwh: u32) -> Self {
        self.protection.over_energy_mwh = energy_mwh;
        self
    }

    /// Set internal over-temperature protection level in preset (`None` disables OTP).
    pub fn with_otp(mut self, temperature: impl Into<Option<Temperature>>) -> Self {
        self.protection.over_temperature = temperature.into();
        self
    }

    /// Set external over-temperature protection level in preset (`None` disables ETP).
    pub fn with_etp(mut self, temperature: impl Into<Option<Temperature>>) -> Self {
        self.protection.external_over_temperature = temperature.into();
        self
    }
}

#[derive(Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum XyPresetBuilderError {
    #[error("Preset group number not set")]
    InvalidGroupIndex,
}

/// Configuration of the protection features (e.g. over-voltage, over-current, over-temperature).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectionConfig {
    /// Under-voltage protection level in millivolts (`0` = disabled).
    pub under_voltage_mv: u32,
    /// Over-voltage protection level in millivolts.
    pub over_voltage_mv: u32,
    /// Over-current protection level in milliamps.
    pub over_current_ma: u32,
    /// Over-power protection level in milliwatts.
    pub over_power_mw: u32,
    /// Over-time protection duration (1-minute resolution; `0` = disabled).
    pub over_time: Duration<u32, 1, 1>,
    /// Over-capacity protection level in milliamp-hours (`0` = disabled).
    pub over_capacity_mah: u32,
    /// Over-energy protection level in milliwatt-hours (`0` = disabled).
    pub over_energy_mwh: u32,
    /// Internal over-temperature protection threshold (`None` = disabled / raw `0`).
    pub over_temperature: Option<Temperature>,
    /// External over-temperature protection threshold (`None` = disabled / raw `0`).
    pub external_over_temperature: Option<Temperature>,
}

impl ProtectionConfig {
    /// Number of contiguous protection registers from `SLvp` (`0x02`) through `SOtp` (`0x0C`).
    pub const CORE_REGISTER_COUNT: usize =
        (XyPresetOffsets::SOtp as usize) - (XyPresetOffsets::SLvp as usize) + 1;

    fn encode_temperature(
        temp: Option<Temperature>,
        unit: TemperatureUnit,
    ) -> Result<u16, PresetEncodingError> {
        match temp {
            None => Ok(0),
            Some(t) => {
                let value = t.as_unit(unit);
                if value <= 0 {
                    return Err(PresetEncodingError::InvalidTemperature);
                }
                Ok(value as u16)
            }
        }
    }

    #[inline]
    fn ensure_nonzero_u16(input: u32, raw: u16) -> Result<u16, PresetEncodingError> {
        if input > 0 && raw == 0 {
            return Err(PresetEncodingError::ThresholdBelowResolution);
        }
        Ok(raw)
    }

    #[inline]
    fn ensure_nonzero_u32(input: u32, raw: u32) -> Result<u32, PresetEncodingError> {
        if input > 0 && raw == 0 {
            return Err(PresetEncodingError::ThresholdBelowResolution);
        }
        Ok(raw)
    }

    /// Encode the 11 contiguous core protection registers (`SLvp` through `SOtp`).
    pub fn encode_registers(
        &self,
        temperature_unit: TemperatureUnit,
        scaling: ScalingFactors,
    ) -> Result<[u16; Self::CORE_REGISTER_COUNT], PresetEncodingError> {
        if self.over_time.to_secs() % 60 != 0 {
            return Err(PresetEncodingError::SubMinuteDurationUnsupported);
        }
        let hours = u16::try_from(self.over_time.to_hours())
            .map_err(|_| PresetEncodingError::DurationOutOfRange)?;
        let minutes = (self.over_time.to_minutes() % 60) as u16;

        let uvp = Self::ensure_nonzero_u16(
            self.under_voltage_mv,
            scaling.voltage_mv_to_raw(self.under_voltage_mv)?,
        )?;
        let ovp = Self::ensure_nonzero_u16(
            self.over_voltage_mv,
            scaling.voltage_mv_to_raw(self.over_voltage_mv)?,
        )?;
        let ocp = Self::ensure_nonzero_u16(
            self.over_current_ma,
            scaling.current_ma_to_raw(self.over_current_ma)?,
        )?;
        let opp = Self::ensure_nonzero_u16(
            self.over_power_mw,
            scaling.power_mw_to_raw(self.over_power_mw)?,
        )?;
        let scaled_capacity = Self::ensure_nonzero_u32(
            self.over_capacity_mah,
            scaling.capacity_mah_to_raw(self.over_capacity_mah)?,
        )?;
        let scaled_energy = Self::ensure_nonzero_u32(
            self.over_energy_mwh,
            scaling.energy_mwh_to_raw(self.over_energy_mwh)?,
        )?;

        Ok([
            uvp,
            ovp,
            ocp,
            opp,
            hours,
            minutes,
            scaled_capacity as u16,
            (scaled_capacity >> 16) as u16,
            scaled_energy as u16,
            (scaled_energy >> 16) as u16,
            Self::encode_temperature(self.over_temperature, temperature_unit)?,
        ])
    }

    /// Encode the external temperature protection register (`SEtp`).
    pub fn encode_external_temperature(
        &self,
        temperature_unit: TemperatureUnit,
    ) -> Result<u16, PresetEncodingError> {
        Self::encode_temperature(self.external_over_temperature, temperature_unit)
    }
}

/// Default protection thresholds: high upper bounds (150 V / 50 A / 3000 W) and
/// disabled (`0` / `None`) for under-voltage, time, capacity, energy, and temperature limits.
impl Default for ProtectionConfig {
    fn default() -> Self {
        ProtectionConfig {
            under_voltage_mv: 0,
            over_voltage_mv: 150_000,
            over_current_ma: 50_000,
            over_power_mw: 3_000_000,
            over_time: Duration::<u32, 1, 1>::hours(0),
            over_capacity_mah: 0,
            over_energy_mwh: 0,
            over_temperature: None,
            external_over_temperature: None,
        }
    }
}

/// The base address of the first preset registers.
///
/// Base address of preset = `PRESET_OFFSET + (group as u16) * 0x10`.
///
/// There are 10 groups: M0 - M9.
pub static PRESET_OFFSET: u16 = 0x50;

/// These are the offsets from the base address of each preset group.
///
/// See [`PRESET_OFFSET`] for calculating the base address of any group.
#[derive(Debug, Copy, Clone, EnumCountMacro, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u16)]
pub enum XyPresetOffsets {
    /// __R/W__ - Voltage setting (scaled by model `voltage_divisor`).
    VSet = 0x00,
    /// __R/W__ - Current setting (scaled by model `current_divisor`).
    ISet = 0x01,
    /// __R/W__ - Low voltage protection.
    SLvp = 0x02,
    /// __R/W__ - Over voltage protection.
    SOvp = 0x03,
    /// __R/W__ - Over current protection.
    SOcp = 0x04,
    /// __R/W__ - Over power protection.
    SOpp = 0x05,
    /// __R/W__ - Over time protection - hours.
    SOhpH = 0x06,
    /// __R/W__ - Over time protection - minutes.
    SoHpM = 0x07,
    /// __R/W__ - Over capacity protection lower 16 bits.
    SOahL = 0x08,
    /// __R/W__ - Over capacity protection upper 16 bits.
    SOahH = 0x09,
    /// __R/W__ - Over energy protection lower 16 bits.
    SOwhL = 0x0A,
    /// __R/W__ - Over energy protection upper 16 bits.
    SOwhH = 0x0B,
    /// __R/W__ - Internal over temperature protection.
    SOtp = 0x0C,
    /// __R/W__ - Power output enable switch when preset is loaded.
    SIni = 0x0D,
    /// __R/W__ - External temperature protection level.
    SEtp = 0x0E,
}

impl XyPresetOffsets {
    /// Return the address of this register provided the group number (0 - 9).
    pub fn address_in_group(&self, group: PresetGroup) -> u16 {
        PRESET_OFFSET + (group as u16 * 0x10) + *self as u16
    }
}

/// This enum represents all possible preset groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum PresetGroup {
    Group0 = 0x00,
    Group1 = 0x01,
    Group2 = 0x02,
    Group3 = 0x03,
    Group4 = 0x04,
    Group5 = 0x05,
    Group6 = 0x06,
    Group7 = 0x07,
    Group8 = 0x08,
    Group9 = 0x09,
}

impl TryFrom<u16> for PresetGroup {
    type Error = ();

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        PresetGroup::try_from(value as u32)
    }
}

impl TryFrom<u32> for PresetGroup {
    type Error = ();

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        use PresetGroup as PG;
        match value {
            0 => Ok(PG::Group0),
            1 => Ok(PG::Group1),
            2 => Ok(PG::Group2),
            3 => Ok(PG::Group3),
            4 => Ok(PG::Group4),
            5 => Ok(PG::Group5),
            6 => Ok(PG::Group6),
            7 => Ok(PG::Group7),
            8 => Ok(PG::Group8),
            9 => Ok(PG::Group9),
            _ => Err(()),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn preset_register_adress() {
        let register = XyPresetOffsets::VSet;

        let address = register.address_in_group(PresetGroup::Group0);
        assert_eq!(address, 0x50);

        let address = register.address_in_group(PresetGroup::Group3);
        assert_eq!(address, 0x80);

        let register = XyPresetOffsets::SOwhL;
        let address = register.address_in_group(PresetGroup::Group3);
        assert_eq!(address, 0x80 + 0x0A);
    }

    #[test]
    fn preset_write_data_generation() {
        // Create a preset with valid, non-overflowing register values and distinct OTP/ETP.
        let preset = XyPresetBuilder::new(PresetGroup::Group3, 5_000, 1_000)
            .with_output(true)
            .with_uvp(1_000)
            .with_ovp(15_000)
            .with_ocp(2_000)
            .with_opp(50_000)
            .with_ohp(Duration::<u32, 1, 1>::hours(10) + Duration::<u32, 1, 1>::minutes(25))
            .with_oahp(0x0012_3450)
            .with_owhp(0x0065_4320)
            .with_otp(Temperature::from_deci(800, TemperatureUnit::Celsius))
            .with_etp(Temperature::Celsius(65))
            .build()
            .unwrap();

        let scaling = ScalingFactors::try_new(10, 10, 10, 10, 10).unwrap();

        let (start_address, write_buffer) = preset
            .generate_write_data_and_offset(TemperatureUnit::Celsius, scaling)
            .unwrap();

        assert_eq!(start_address, 0x80);

        let expected_oah = 0x0012_3450u32 / 10;
        let expected_owh = 0x0065_4320u32 / 10;
        assert_eq!(
            write_buffer,
            [
                500,                         // VSet
                100,                         // ISet
                100,                         // SLvp
                1_500,                       // SOvp
                200,                         // SOcp
                5_000,                       // SOpp
                10,                          // SOhpH
                25,                          // SoHpM
                expected_oah as u16,         // SOahL
                (expected_oah >> 16) as u16, // SOahH
                expected_owh as u16,         // SOwhL
                (expected_owh >> 16) as u16, // SOwhH
                80,                          // SOtp
                1,                           // SIni
                65,                          // SEtp (distinct from SOtp)
            ]
        );
    }

    #[test]
    fn preset_disabled_temperature_encodes_zero_in_fahrenheit() {
        let prot = ProtectionConfig::default();
        let scaling = ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap();

        let regs = prot
            .encode_registers(TemperatureUnit::Fahrenheit, scaling)
            .unwrap();
        assert_eq!(regs[10], 0, "disabled OTP must encode to 0, not 32°F");
        assert_eq!(
            prot.encode_external_temperature(TemperatureUnit::Fahrenheit)
                .unwrap(),
            0
        );
    }

    #[test]
    fn preset_encoding_rejects_invalid_inputs() {
        let scaling = ScalingFactors::try_new(10, 10, 10, 10, 10).unwrap();

        // Overflowing power (> 65535 * 10)
        let bad_opp = XyPresetBuilder::new(PresetGroup::Group0, 5_000, 1_000)
            .with_opp(0x00FF_FFFF)
            .build()
            .unwrap();
        assert_eq!(
            bad_opp.generate_write_data_and_offset(TemperatureUnit::Celsius, scaling),
            Err(PresetEncodingError::Scaling(ScalingError::OutOfRange))
        );

        // Overflowing duration hours (> u16::MAX)
        let bad_hours = ProtectionConfig {
            over_time: Duration::<u32, 1, 1>::hours(70_000),
            ..Default::default()
        };
        assert_eq!(
            bad_hours.encode_registers(
                TemperatureUnit::Celsius,
                ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap()
            ),
            Err(PresetEncodingError::DurationOutOfRange)
        );

        // Sub-minute duration would silently truncate to 0 (disabled)
        let bad_secs = ProtectionConfig {
            over_time: Duration::<u32, 1, 1>::secs(30),
            ..Default::default()
        };
        assert_eq!(
            bad_secs.encode_registers(
                TemperatureUnit::Celsius,
                ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap()
            ),
            Err(PresetEncodingError::SubMinuteDurationUnsupported)
        );

        // Negative temperature cannot be encoded into unsigned register
        let bad_temp = ProtectionConfig {
            over_temperature: Some(Temperature::Celsius(-5)),
            ..Default::default()
        };
        assert_eq!(
            bad_temp.encode_registers(
                TemperatureUnit::Celsius,
                ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap()
            ),
            Err(PresetEncodingError::InvalidTemperature)
        );

        // Enabled temperature that resolves to raw 0 (the disabled sentinel) must be rejected
        let zero_c = ProtectionConfig {
            over_temperature: Some(Temperature::Celsius(0)),
            ..Default::default()
        };
        assert_eq!(
            zero_c.encode_registers(
                TemperatureUnit::Celsius,
                ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap()
            ),
            Err(PresetEncodingError::InvalidTemperature)
        );

        let freezing_f_in_c = ProtectionConfig {
            external_over_temperature: Some(Temperature::Fahrenheit(32)),
            ..Default::default()
        };
        assert_eq!(
            freezing_f_in_c.encode_external_temperature(TemperatureUnit::Celsius),
            Err(PresetEncodingError::InvalidTemperature)
        );

        // Non-zero thresholds below register resolution would truncate to 0 (disabled)
        let xy7025 = ScalingFactors::try_new(10, 10, 1000, 10, 100).unwrap();
        for bad_cfg in [
            ProtectionConfig {
                under_voltage_mv: 5,
                ..Default::default()
            },
            ProtectionConfig {
                over_voltage_mv: 5,
                ..Default::default()
            },
            ProtectionConfig {
                over_current_ma: 5,
                ..Default::default()
            },
            ProtectionConfig {
                over_power_mw: 999,
                ..Default::default()
            },
            ProtectionConfig {
                over_capacity_mah: 9,
                ..Default::default()
            },
            ProtectionConfig {
                over_energy_mwh: 99,
                ..Default::default()
            },
        ] {
            assert_eq!(
                bad_cfg.encode_registers(TemperatureUnit::Celsius, xy7025),
                Err(PresetEncodingError::ThresholdBelowResolution)
            );
        }
    }
}
